# Workbench M3 · Models and inference path validation

Run from `workbench/` with an existing server. Use the actual listening port.

```sh
WORKBENCH_SERVER=http://127.0.0.1:4096 cargo run --locked
# Alternatively, use the local service registration
WORKBENCH_SERVER=discover cargo run --locked
# Optional client-side provider filter (fail-closed)
WORKBENCH_PROVIDER=litellm WORKBENCH_SERVER=discover cargo run --locked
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

## Models and inference path (M3)

`opencode-pickers` at pinned OpenCode `74949959` was evaluated and not adopted:
it spans 29 source files and couples `opencode-search`, `opencode-i18n`,
`opencode-ui`, `PickerHost`, `ModelHover`, `EffortFlyout`, `view::layer`,
`hover::poll`, and `/api/provider`, `/api/agent`, `/api/config`, presets,
favorites/recents, Console accounts, and usage meters. Workbench therefore uses
a small native `SESSION MODEL` selector in the sidebar (`workbench/src/models.rs`
and `workbench/src/main.rs`).

| Endpoint / Event | Contract verified against 2.2.6 |
| --- | --- |
| `GET /api/session/{id}` | Reads `data.id`, `data.location.directory`, and `data.model`. |
| `GET /api/model?location[directory]=…&types=chat` | Lists chat models in `data`; Workbench keeps only `enabled != false`, `providerID`, and `id`. Never log raw responses: OpenCode echoes provider `settings` (including `apiKey`). |
| `GET /api/model/default?location[directory]=…` | Used when `session.model` is `null`; returns `{"data": {"providerID": …, "id": …}}`. |
| `POST /api/session/{id}/model` | Sends `{"model": {"providerID": …, "id": …}}`. Returns `204` even for unknown/unconfigured models. |
| `session.model.selected` | Triggers a snapshot refresh for the selected session. |
| `session.step.failed` / `session.execution.failed` | On `401`/`403`, OpenCode 2.2.6 emits `error.type = "provider.auth"` with `error.status` (`401` or `403`). Unconfigured models fail at prompt time with `error.type = "provider.no-route"` (no HTTP status). |
| `session.retry.scheduled` | On `429` (`provider.rate-limit`) and `503` (`provider.internal`), OpenCode 2.2.6 keeps retrying and emits `session.retry.scheduled` rather than `session.execution.failed`. Workbench surfaces the sanitized banner while staying `Running` so the user can stop. |

Workbench does not fall back to the first catalog entry when a selected model
is missing or revoked, and does not submit prompts while a model switch is in
flight or unconfirmed. Setting `WORKBENCH_PROVIDER` restricts the picker to one
provider ID (fail-closed if empty). Actual routing enforcement still belongs on
the OpenCode server (`enabled_providers` plus pinned `model` and `small_model`,
since OpenCode uses `small_model` for session titles) and on the LiteLLM
gateway (virtual key allowlist), because `POST /api/session/{id}/model` returns
`204` for unknown models.

Keep gateway credentials strictly server-side. OpenCode 2.2.6 resolves
`{env:LITELLM_VIRTUAL_KEY}` inside `opencode.json`. See the sanitized example
at [opencode-litellm.example.json](examples/opencode-litellm.example.json).
`model_error` only uses HTTP status codes and structured `error.type` values,
never upstream `message` or `response.body`.

## Tool details, MCP permissions, and shortcuts (M4)

| Endpoint / Event | Contract verified against 2.2.6 |
| --- | --- |
| `POST /api/session/{id}/permission/{requestID}/reply` | Sends `{"decision": "once" \| "reject"}`. Returns `204` once; stale or already-resolved IDs return `404` (`PermissionNotFoundError`), mapped to `Failure::Stale`. |
| `permission.asked` / `permission.replied` | Parsed with `opencode_kit::model::parse_permission` into FIFO queue (`workbench/src/permissions.rs`). Code Mode MCP permissions use underscore actions (e.g. `devmcp_confirm_action`) with arguments under `metadata.input`. |
| `GET /api/mcp?location[directory]=…` | Lists MCP servers configured via `{"mcp": {"servers": {…}}}` in `opencode.jsonc`; `/api/location/reload` reloads project config. |
| `GET /api/session/{id}/message?order=asc` | Tool parts carry `time.{created,ran,completed}`, `state.metadata.toolCalls` (nested Code Mode MCP calls), and `state.content`. Workbench extracts bounded plain-text summaries/outputs (4096 chars, ANSI/control stripped) and renders non-`text` blocks as `[unsupported content: <type>] …` in a collapsible `Tools (N)` panel without duplicating the full transcript. |

Permissions never infer approval from closing dialogs, switching sessions, or
disconnecting. Disconnect resets in-flight `Sending` back to `Idle` and
reconnect restores unresolved requests from REST. Keyboard shortcuts use `⌘`
(ignored during IME composition): `⌘N` new session, `⌘K` session search,
`⌘M` model menu, `⌘L` focus composer, and `Escape` to close overlays/menus/search.

Run the isolated MCP harness from the repository root:

```sh
python3 dev/m4-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2
```

## Interactive plan views (M6)

`rune-parts` at pinned OpenCode `74949959` was inspected
(`packages/desktop/crates/rune-parts/src/{catalog,view}.rs`): it parses
```` ```ui ```` fences into 18 read-only catalog parts rendered via
`view::outline`, and `toggle`, `button`, and `field` (`view.rs:254-273`) have
no callbacks, state, IDs, or submission events. `session-view::genui` renders
```` ```ui ```` outlines read-only inside assistant replies.

Per the plan fallback, Workbench implements one fixed Rune task editor
(`workbench/src/plan_view.rs` and `plan_panel` in `workbench/src/main.rs`)
backed by a strict versioned ```` ```workbench-plan ```` JSON fence:

- `version` must equal `1` (unsupported versions render as bounded plain text
  with no controls).
- Size capped at `16 KiB`, `1..=50` tasks, unique ASCII IDs (`<= 64` chars),
  sanitized titles/details (`<= 240` chars), allowlisted `allowed_actions`
  (`"reorder"`, `"submit"`), and `session_id` must match the active session.
- Unsent reorder edits stay local in memory. Submitting sends a normal user
  prompt (`Reviewed plan (view_id=…, revision=…):\n1. [id] Title`), rejecting
  stale revisions and duplicate submissions while in flight or submitted. Any
  follow-up tool call flows through OpenCode's ordinary permission prompt.
- On reopen/refresh, `Plans::reconcile` scans user messages for a valid
  permutation submission matching `(view_id, revision)`, restores the reviewed
  order, and locks the editor as `Submitted`.

Run the isolated M6 harness from the repository root:

```sh
python3 dev/m6-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2
```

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


With `--stream`, the harness also starts a loopback relay, sets
`WORKBENCH_PROVIDER=mock`, and enables `WORKBENCH_FIXTURE_POLICY=1` on the
mock OpenAI-compatible server. It verifies `fixture-chat` selection and
persistence across session switches and two GUI process launches, streaming,
cancellation, reconnect recovery, tool calling (`tool:edit` on `fixture-chat`),
`x-litellm-call-id` request ID logging, sanitized handling of real OpenCode
2.2.6 `401`/`403` (`session.execution.failed`) and `429`/`503`
(`session.retry.scheduled`) events in `live_inference_errors`, and rejection of
`fixture-denied` both by OpenCode (`provider.no-route` after a `204` switch)
and directly at the mock endpoint (`403`). These are fixture checks only; no
live LiteLLM gateway was contacted.

[hub]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/client/hub.rs
[transcript]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-kit/src/model/transcript.rs
