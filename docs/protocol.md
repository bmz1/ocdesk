# Workbench M2 · Streaming OpenCode 2.x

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
unexpected response envelopes show incompatible API.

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
obsolete jobs are skipped. Already running reads may finish.

## Send, stop and recover

Select a project and use **+ New session** or open an existing session.
Wait for Events connected. Enter submits, Shift+Enter inserts a newline
and IME preedit stays in Rune. Unsaved drafts follow the project and
session in memory. Stop requests interruption. Permissions are counted
only. Use the existing OpenCode client for decisions.

| Endpoint | Contract |
| --- | --- |
| `POST /api/session` | Send location.directory from the project's canonical directory. Read data.id and data.projectID. |
| `POST /api/session/{id}/prompt` | Send text and a kit-generated message id. Admission returns the same data.id. |
| `POST /api/session/{id}/interrupt` | Send an empty object. The interrupted flag acknowledges the request. The execution event confirms the outcome. |
| `GET /api/session/active` | Keys in data identify active sessions. |
| `GET /api/session/{id}/permission` | Refresh the selected session's pending requests. |
| `GET /api/session/{id}/inbox` | Check pending delivery by ID alongside history before offering retry. |
| `GET /api/event` | SSE handshake, session events and heartbeats. |

The connection owns one [kit EventHub][hub]. Its [worker][worker] handles
bounded reconnect delays and a 45-second idle threshold. Dropping the
hub closes the subscription and leaves the server running. Each Rune poll
drains a batch. Only the selected session and matching project (when
present) reach the timeline. Kit [Transcript][transcript] applies changes
by assistantMessageID and part ordinal or tool ID. The other sessions
reload from REST on selection.

No offset for live-only deltas is available. During a snapshot read,
buffer events and skip replay for already completed assistant steps.
OpenCode 2.2.6 projects an empty in-progress text block until its end.
Across a disconnect, mark open steps as gapped and suppress uncertain
suffixes until a complete block or authoritative history arrives. This
can temporarily pause visible text. Refresh history, activity, permissions
and inbox when the stream opens again and after terminal execution events.

A write runs independently of the read queue. On lost admission response
the UI checks the original ID in both history and inbox. An unsuccessful
check does not send anything. Only a successful check finding neither
offers **Retry prompt**, which reuses the ID and requires a click.

## Evidence

Run the opt-in check from the repository root with the pinned CLI.
It uses the existing isolated protocol harness and deterministic model.
The harness creates the session, runs a shell tool and saves the server
history in its temporary directory. Workbench independently fetches the
index and history over authenticated HTTP twice, first by explicit address
and then via a temporary registration for the same server. The test compares ordered IDs,
tool ID and output, then selects the user prompt in Rune's headless view.

```sh
python3 dev/m3-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2 --workbench --stream
```

[adapter]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/apps/desktop/src/workspace/servers/adapter/sidecar.rs
[local]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/local_service.rs
[client]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/client.rs
[worker]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/client/worker.rs
[pager]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/apps/desktop/src/session/pages/worker.rs
[ops]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/session_ops.rs


With `--stream`, the harness also starts a loopback relay. It closes the
SSE socket after the second answer starts, while the actual server keeps
running. The test compares ordered messages and answer text to REST,
then repeats in a fresh process. Finally two launches of the Workbench
binary check the prompt and answer in Rune's headless element tree.

[hub]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/client/hub.rs
[transcript]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/model/transcript.rs
