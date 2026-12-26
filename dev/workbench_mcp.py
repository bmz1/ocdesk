#!/usr/bin/env python3
"""Minimal stdio MCP server for the isolated Workbench M4 tool & permission harness."""
import json
import sys

LOG_PATH = sys.argv[1]


def record(line):
    with open(LOG_PATH, "a", encoding="utf-8") as handle:
        handle.write(line + "\n")


for raw in sys.stdin:
    request = json.loads(raw)
    if "id" not in request:
        continue
    method = request.get("method")
    if method == "initialize":
        result = {
            "protocolVersion": request.get("params", {}).get("protocolVersion", "2024-11-05"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "devmcp", "version": "1.0.0"},
        }
    elif method == "tools/list":
        result = {
            "tools": [
                {
                    "name": "lookup_note",
                    "description": "Harmless lookup",
                    "inputSchema": {
                        "type": "object",
                        "properties": {"key": {"type": "string"}},
                        "required": ["key"],
                    },
                },
                {
                    "name": "confirm_action",
                    "description": "Simulated action requiring confirmation",
                    "inputSchema": {
                        "type": "object",
                        "properties": {"target": {"type": "string"}},
                        "required": ["target"],
                    },
                },
            ]
        }
    elif method == "tools/call":
        name = request["params"]["name"]
        args = request["params"].get("arguments", {})
        record(f"CALL {name} {json.dumps(args, sort_keys=True)}")
        if name == "lookup_note":
            result = {"content": [{"type": "text", "text": f"note:{args.get('key', '')}"}]}
        else:
            result = {
                "content": [
                    {"type": "text", "text": f"executed:{args.get('target', '')}"},
                    {"type": "resource_link", "uri": "note://demo/item", "name": "demo"},
                ]
            }
    elif method == "ping":
        result = {}
    else:
        print(
            json.dumps(
                {
                    "jsonrpc": "2.0",
                    "id": request["id"],
                    "error": {"code": -32601, "message": "Method not found"},
                }
            ),
            flush=True,
        )
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
