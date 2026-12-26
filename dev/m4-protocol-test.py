#!/usr/bin/env python3
"""M4 MCP permission, reconnect, and tool-result harness against real opencode 2.2.6.

Usage: python3 dev/m4-protocol-test.py /path/to/opencode2
"""
import base64
import json
import os
from pathlib import Path
import queue
import re
import select
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("OCDESK_OPENCODE", "opencode2")
    with tempfile.TemporaryDirectory(prefix="ocdesk-m4-") as tmp:
        work = Path(tmp)
        project = work / "project"
        project.mkdir()
        subprocess.run(["git", "init", "-q", str(project)], check=True)
        (project / "README.md").write_text("M4 test\n")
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
            {"action": "devmcp_lookup_note", "resource": "*", "effect": "allow"},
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
            OPENCODE_SERVER_PASSWORD="m4-test-only",
        )
        mock_env = dict(os.environ, WORKBENCH_M4_MCP="1")
        mock = subprocess.Popen(
            [sys.executable, str(ROOT / "dev/mock_llm.py"), str(mock_port)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            env=mock_env,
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
            auth = "Basic " + base64.b64encode(b"opencode:m4-test-only").decode()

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
            sid = request("/api/session", {"location": {"directory": str(project)}})["data"]["id"]
            assert sid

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

            port = urllib.parse.urlsplit(base).port
            cut = work / "cut-stream"

            class Relay(socketserver.BaseRequestHandler):
                def handle(self):
                    with socket.create_connection(("127.0.0.1", port)) as upstream:
                        pair = [self.request, upstream]
                        prefix = b""
                        try:
                            while True:
                                if prefix.startswith(b"GET /api/event ") and cut.exists():
                                    cut.unlink()
                                    return
                                for src in select.select(pair, [], [], 0.05)[0]:
                                    data = src.recv(65536)
                                    if not data:
                                        return
                                    if src is self.request and len(prefix) < 32:
                                        prefix += data[:32]
                                    pair[1 - pair.index(src)].sendall(data)
                        except OSError:
                            return

            with socketserver.ThreadingTCPServer(("127.0.0.1", 0), Relay) as relay:
                relay.daemon_threads = True
                threading.Thread(target=relay.serve_forever, daemon=True).start()
                try:
                    test_env = dict(
                        os.environ,
                        WORKBENCH_SERVER=f"http://127.0.0.1:{relay.server_address[1]}",
                        OPENCODE_SERVER_PASSWORD=env["OPENCODE_SERVER_PASSWORD"],
                        WORKBENCH_M4=str(work),
                    )
                    subprocess.run(
                        [test_binary, "live_mcp_permissions_and_tools", "--ignored", "--nocapture"],
                        cwd=ROOT / "workbench",
                        check=True,
                        timeout=120,
                        env=test_env,
                    )
                finally:
                    relay.shutdown()

            # Double-reply to the already-resolved permission ID must return 404.
            last_id = (work / "last-permission-id").read_text().strip()
            stale = urllib.request.Request(
                f"{base}/api/session/{sid}/permission/{last_id}/reply",
                data=json.dumps({"decision": "reject"}).encode(),
                headers={"Authorization": auth, "Content-Type": "application/json"},
            )
            try:
                opener.open(stale, timeout=10).close()
            except urllib.error.HTTPError as err:
                assert err.code == 404, err.code
            else:
                raise AssertionError("expected 404 for already-resolved permission ID")
            assert not cut.exists(), "SSE relay never cut the stream"
            print("M4 MCP permission and tool harness passed", flush=True)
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
