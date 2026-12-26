# Workbench M1 · Read-only OpenCode 2.x

Run from `workbench/` with an existing server. Use the actual listening port.

```sh
WORKBENCH_SERVER=http://127.0.0.1:4096 cargo run --locked
# Alternatively, use the local service registration
WORKBENCH_SERVER=discover cargo run --locked
```

With the variable unset, the M0 temperature fixture remains available and
is labelled LOCAL FIXTURE. A failed connection stays in server mode.
Retry rereads the registration in discovery mode and refreshes the session
index. Explicit address and password changes require restarting the app.

## Connection

The [desktop adapter][adapter] uses [kit discovery][local]. Workbench
opts in via `discover` and uses kit's read_local_service. It checks
`$XDG_STATE_HOME/opencode/service.json` (default ~/.local/state, filename
service-local.json for the local channel), then OPENCODE_CONFIG_DIR and
the XDG config directory's opencode/service.json. It uses only that
registration's password. No service is spawned.

Explicit mode accepts HTTP with a numeric loopback address and nonzero
port. It uses OPENCODE_SERVER_PASSWORD if set. Both modes use [kit's
Basic convention][client] with username opencode. The HTTP adapter
disables proxies and redirects. A 12-second request deadline, 32 MiB
per response and 500 pages per list bound reads. HTTP 401/403 is
unauthorized. Network failures show offline. Non-v2 version strings and
unexpected response envelopes show incompatible API. No writes or SSE.

## Routes verified against 2.2.6

| GET | Interpretation |
| --- | --- |
| `/api/info` | Read top-level version before requesting the index. |
| `/api/project` | Bare array. Display name, canonical basename or ID. |
| `/api/session?limit=100&parentID=null&archived=false&order=desc` | Global recent root sessions in data. Group by projectID matching project.id. |
| `/api/session/{id}/message?limit=100&order=asc` | Read data in chronological pages into kit parse_messages and Transcript. |

The [kit worker][worker] lists across the server. Workbench groups worktrees
by project ID, without guessing scope from directory names. Session IDs
identify history. The [desktop pager][pager] starts newest first. Workbench
uses [kit's ascending traversal][ops] for full history. On either list,
follow cursor.next with just limit and percent-encoded cursor, stopping
on an empty page or absent next. A repeated cursor is an error.

Two worker threads handle discovery, reads and parsing. Each request gets
a generation, project and session. The Rune poll callback accepts only the
current tuple. Changing selection clears the old view immediately. Queued
obsolete jobs are skipped. Already running reads may finish. This is a
snapshot and does not track concurrent edits or live deltas.

## Evidence

Run the opt-in check from the repository root with the pinned CLI.
It uses the existing isolated protocol harness and deterministic model.
The harness creates the session, runs a shell tool and saves the server
history in its temporary directory. Workbench independently fetches the
index and history over authenticated HTTP twice, first by explicit address
and then via a temporary registration for the same server. The test compares ordered IDs,
tool ID and output, then selects the user prompt in Rune's headless view.

```sh
python3 dev/m3-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2 --workbench
```

[adapter]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/apps/desktop/src/workspace/servers/adapter/sidecar.rs
[local]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/local_service.rs
[client]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/client.rs
[worker]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/client/worker.rs
[pager]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/apps/desktop/src/session/pages/worker.rs
[ops]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/session_ops.rs
