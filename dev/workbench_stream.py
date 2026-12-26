"""Opt-in Workbench M2 test. Forward only to the harness's loopback server."""
import json
import os
import select
import socket
import socketserver
import subprocess
import threading
import urllib.parse


def exercise(binary, cwd, base, password, work):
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
            env = dict(os.environ, WORKBENCH_SERVER=f"http://127.0.0.1:{relay.server_address[1]}",
                       OPENCODE_SERVER_PASSWORD=password, WORKBENCH_M2=str(work), WORKBENCH_PROVIDER="mock")
            for test in ("live_turns", "live_restart"):
                subprocess.run([binary, test, "--ignored", "--nocapture"], cwd=cwd,
                               check=True, timeout=100, env=env)
            # Start the actual GUI twice against the still-running external
            # server. Inspect Rune's last frame, not the test host's model.
            for attempt in range(2):
                tree = work / f"restart-{attempt}.json"
                subprocess.run(
                    ["cargo", "run", "--locked", "--", "--frames", "240", "--tree", str(tree),
                     "--snap", str(work / "restart.png"), "--size", "1080x720", "--scale", "1"],
                    cwd=cwd, env=env, check=True, timeout=180,
                )
                elements = json.loads(tree.read_text())["elements"]
                labels = [el.get("text", "") for el in elements]
                assert "mock/fixture-chat" in labels, "missing restored model"
                assert "Events connected" in labels, "GUI did not subscribe"
                assert any("slow reconnect" in label for label in labels), "missing second prompt"
                assert any("deliberately slow" in label for label in labels), "missing final answer"
                print("GUI process rendered server history", attempt + 1, flush=True)
            assert not cut.exists(), "SSE relay never disconnected"
            subprocess.run(
                [binary, "live_inference_errors", "--ignored", "--nocapture"],
                cwd=cwd, check=True, timeout=100, env=env,
            )
        finally:
            relay.shutdown()
