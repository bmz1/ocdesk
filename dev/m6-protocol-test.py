#!/usr/bin/env python3
"""M6 interactive plan view harness against real opencode 2.2.6 + devmcp.

Usage: python3 dev/m6-protocol-test.py /path/to/opencode2
"""
import base64
import json
import os
from pathlib import Path
import queue
import re
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("OCDESK_OPENCODE", "opencode2")
    with tempfile.TemporaryDirectory(prefix="ocdesk-m6-") as tmp:
        work = Path(tmp)
        project = work / "project"
        project.mkdir()
        subprocess.run(["git", "init", "-q", str(project)], check=True)
        (project / "README.md").write_text("M6 test\n")
        subprocess.run(["git", "-C", str(project), "add", "."], check=True)
        subprocess.run(
            ["git", "-C", str(project), "-c", "user.name=QA", "-c", "user.email=qa@example.com", "commit", "-qm", "init"],
            check=True,
        )
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            mock_port = sock.getsockname()[1]
        mcp_log = work / "mcp.log"
        mcp_cfg = {
            "servers": {
                "devmcp": {
                    "type": "local",
                    "command": [sys.executable, str(ROOT / "dev/workbench_mcp.py"), str(mcp_log)],
                }
            }
        }
        perms = [
            {"action": "*", "resource": "*", "effect": "ask"},
            {"action": "execute", "resource": "*", "effect": "allow"},
        ]
        config = work / "config" / "opencode"
        config.mkdir(parents=True)
        settings = json.loads((ROOT / "dev/xdg/opencode/opencode.json").read_text())
        settings["enabled_providers"] = ["mock"]
        settings["provider"]["mock"]["options"]["baseURL"] = f"http://127.0.0.1:{mock_port}/v1"
        settings["mcp"] = mcp_cfg
        settings["permissions"] = perms
        (config / "opencode.json").write_text(json.dumps(settings))
        (project / "opencode.jsonc").write_text(json.dumps({"mcp": mcp_cfg, "permissions": perms}))

        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(work / "config"),
            XDG_DATA_HOME=str(work / "data"),
            OPENCODE_SERVER_PASSWORD="m6-test-only",
        )
        mock = subprocess.Popen(
            [sys.executable, str(ROOT / "dev/mock_llm.py"), str(mock_port)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            env=dict(os.environ, WORKBENCH_M6_PLAN="1"),
        )
        server = subprocess.Popen(
            [binary, "serve", "--hostname", "127.0.0.1", "--port", "0"],
            env=env,
            cwd=project,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        try:
            lines = queue.Queue()
            threading.Thread(target=lambda: [lines.put(l) for l in server.stdout], daemon=True).start()
            base = None
            deadline = time.monotonic() + 40
            while time.monotonic() < deadline:
                match = re.search(r"server listening on (http://127\.0\.0\.1:\d+)", lines.get(timeout=40))
                if match:
                    base = match.group(1)
                    break
            assert base, "opencode did not start"
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            auth = "Basic " + base64.b64encode(b"opencode:m6-test-only").decode()

            def request(path, body=None):
                raw = None if body is None else json.dumps(body).encode()
                req = urllib.request.Request(
                    base + path,
                    data=raw,
                    headers={"Authorization": auth, "Content-Type": "application/json"},
                )
                with opener.open(req, timeout=20) as response:
                    data = response.read()
                    return json.loads(data) if data else None

            assert request("/api/info")["version"] == "2.2.6"
            request("/api/location/reload", {})
            query = urllib.parse.urlencode({"location[directory]": str(project)})
            until = time.monotonic() + 15
            while time.monotonic() < until:
                servers = request(f"/api/mcp?{query}")["data"]
                if any(s["name"] == "devmcp" and s["status"]["status"] == "connected" for s in servers):
                    break
                time.sleep(0.1)
            else:
                raise AssertionError("devmcp did not connect")
            request("/api/session", {"location": {"directory": str(project)}})

            build = subprocess.run(
                ["cargo", "test", "--locked", "--no-run", "--message-format=json"],
                cwd=ROOT / "workbench",
                check=True,
                stdout=subprocess.PIPE,
                text=True,
            )
            test_binary = next(
                a["executable"]
                for a in map(json.loads, build.stdout.splitlines())
                if a.get("executable") and a["target"]["name"] == "rune-workbench"
            )
            test_env = dict(
                os.environ,
                WORKBENCH_SERVER=base,
                OPENCODE_SERVER_PASSWORD=env["OPENCODE_SERVER_PASSWORD"],
                WORKBENCH_M6=str(work),
            )
            subprocess.run(
                [test_binary, "live_plan_edit_submit_and_reopen", "--ignored", "--nocapture"],
                cwd=ROOT / "workbench",
                check=True,
                timeout=120,
                env=test_env,
            )
            print("M6 interactive plan harness passed", flush=True)
        finally:
            for child in (server, mock):
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()


if __name__ == "__main__":
    main()
