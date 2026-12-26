# Rune Workbench · M4 automated checks passed (pilot & live gateway pending)

Base ocdesk `7508c9472703dd4a87f6f24ff53c5a75642ed629`, M2 `9c62fb4`, M3 `bb5fd86`.
Branch: `feat/rune-workbench-m4`; pre-existing deleted `docs/*` files,
`docs/rune-workbench-plan.md`, and `mise.toml` preserved untouched.
Standalone workspace: `workbench/`. See
[embedding evidence](embedding.md) and [protocol notes](protocol.md).

- OpenCode dev snapshot `749499592f03a9d566f94e3a5feadb7f13cef7a8`
- Rune `https://github.com/anomalyco/rune` at `591bc516d500b169855c176a50eab40f38c11dec`
- Rust 1.99.1 (58cf8f9c3), macOS 27.2.1 arm64, SDK 27.3
- Resolved blocker. A net-trust-only crate reproduced E0433 with ureq 3.6.0.
  `cargo update -p ureq --precise 3.5.0` matched upstream and passed
  `cargo check` in isolation. Keep the lockfile when rebuilding.

## M4 · Tool interactions and daily use

Status: **automated fixture and real OpenCode 2.2.6 MCP checks passed;
internal-tester walkthrough, approved dev MCP, and live LiteLLM gateway
verification pending**.

- **Changes**:
  - [permissions.rs](../workbench/src/permissions.rs) + `connection.rs` +
    `sessions.rs` + `turn.rs`: FIFO pending permission queue reusing
    `opencode_kit::model::parse_permission`, exact action/resources/bounded
    arguments display, `Allow once` (`"once"`) and `Deny` (`"reject"`) only,
    duplicate-click guard (`Sending`), disconnect resets `Sending` → `Idle`
    without inferring approval, `404` (`PermissionNotFoundError`) mapped to
    `Failure::Stale` (drops dead request and shows stale notice), late receipt
    after server removal ignored.
  - [tools.rs](../workbench/src/tools.rs) + `connection.rs` + `main.rs`:
    Extracts lightweight per-tool metadata during existing message pagination
    (no transcript duplication) for a collapsible `Tools (N)` panel: tool name
    plus nested Code Mode MCP tool names, status, elapsed time, one-line
    summary, expandable output bounded to `4096` chars (ANSI/control stripped),
    and non-`text` blocks shown safely as `[unsupported content: <type>] …`.
  - [main.rs](../workbench/src/main.rs) + `sessions.rs`: `⌘N` new session,
    `⌘K` session search (filters title/ID within selected project), `⌘M` model
    menu, `⌘L` focus composer, `Escape` closes diagram/model menu/search
    (ignored during IME composition).
  - Harness: [workbench_mcp.py](../dev/workbench_mcp.py) (`lookup_note` and
    `confirm_action` returning text + `resource_link`),
    [m4-protocol-test.py](../dev/m4-protocol-test.py), `WORKBENCH_M4_MCP=1`
    gate in `dev/mock_llm.py`, and
    [verification/m4.rs](../workbench/src/verification/m4.rs).
- **Evidence**:
  - From `workbench/`: `cargo fmt --all -- --check`, `cargo check --locked`,
    `cargo clippy --workspace --all-targets --locked -- -D warnings`, and
    `cargo test --workspace --locked` passed (`17 passed; 0 failed; 5 ignored`).
    Covers FIFO permission deny/allow/disconnect/stale-404/late-receipt,
    tool elapsed time/4 KiB UTF-8 truncation/ANSI strip/unsupported blocks,
    `⌘K`/`⌘M`/`⌘L`/`Escape` shortcuts, session filtering, text selection,
    dark + light mode, resize (`1080×720` → `760×540`), and a 200-message
    conversation with a 50 KiB tool output.
  - From root: `python3 dev/m4-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2`
    passed (2.99s): `lookup_note` ran without prompting (1 call logged, elapsed
    time + nested name extracted); `confirm_action` denied via `"reject"` left
    `0` executions in `mcp.log`; SSE drop while unresolved restored the pending
    request on reconnect; `"once"` executed `confirm_action` **exactly once**
    and captured text + `note://demo/item`; double-reply returned `404`.
  - Regressions passed: `python3 dev/m3-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2 --workbench --stream`,
    `python3 dev/desktop-features-test.py /tmp/m0-cli/node_modules/.bin/opencode2`,
    and `py_compile` across all modified/new Python scripts.
- **Exceptions**: `shellcheck` is not installed locally (no `.sh` files
  modified). Apple `ld` emits the existing compact-unwind debug warning.
  System clipboard copy (`⌘C`) and native OS `⌘` shortcut dispatch / resizing
  were not manually exercised in a live window; headless Rune verified
  `handle_key`, text selection, dark/light `Env`, and two viewport sizes.
- **Remaining risks / blockers**:
  - Internal tester walkthrough, approved company dev MCP server test, and
    live LiteLLM gateway verification (from M3) require human/company access.
  - Only `Allow once` and `Deny` are implemented (no `Always` rule saving).
  - Unsaved drafts remain in memory only.
- **Next smallest task**: Run the first-release workflow with an internal
  tester against an approved dev MCP server and LiteLLM gateway, or begin M5
  packaging prep.

## M3 · Validate the internal inference path

Committed on `feat/rune-workbench-m3` (`bb5fd86`). **Fixture checks passed;
live LiteLLM gateway verification pending**. Native `SESSION MODEL` selector
(after evaluating `opencode-pickers`), sanitized `401`/`403`/`429`/`503` and
`provider.no-route` handling (including `session.retry.scheduled`),
`WORKBENCH_PROVIDER` fail-closed filter, sanitized
[opencode-litellm.example.json](examples/opencode-litellm.example.json), and
real OpenCode 2.2.6 fixture harness all passed. See [protocol notes](protocol.md).

## M2 · Send, stream, cancel and recover

Base `c73e9f3`. Pins unchanged. [Launch and protocol](protocol.md).
Run `WORKBENCH_SERVER=discover cargo run --locked` in workbench with
an existing local server. Unset keeps the M0 fixture. Drafts are in memory.

- M2 checks passed at commit `9c62fb4` (10 deterministic tests, 3 opt-in live
  tests, SSE disconnect/reconnect relay, 2 GUI launches, root 206 tests).
- No open M2 blocker. A gapped step can pause until authoritative text
  arrives. Native OS keyboard and IME behavior were not tested.

## M1 · Read a live session

Base `7c3417e`. Explicit and discovery reads passed against 2.2.6.
A temporary registration with no client password in the environment
tested discovery. All four IDs, the tool ID and output matched. Synthetic
Alpha and Beta sessions with identical titles rejected late responses.
The M2 harness reruns these checks. Direct ureq 3.5.0 and base64 0.23.1
were already locked.

## M0 reproduction

From the repository root with a fresh temporary checkout for the reference

```sh
git clone --filter=blob:none --sparse https://github.com/anomalyco/opencode.git /tmp/oc-m0-up
git -C /tmp/oc-m0-up sparse-checkout set packages/desktop
git -C /tmp/oc-m0-up checkout 749499592f03a9d566f94e3a5feadb7f13cef7a8
(cd /tmp/oc-m0-up/packages/desktop && cargo run -p session-view --example read_only)
cd workbench
cargo metadata --format-version 1 --locked > /tmp/workbench-metadata.json
cargo tree --locked -d
cargo fmt --all -- --check
cargo check --locked
cargo test --workspace --locked -- --nocapture
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --locked
```

Root regression commands

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
shellcheck packaging/linux/*.sh packaging/macos/*.sh dev/*.sh
npm install --prefix /tmp/m0-cli @opencode/cli@2.2.6
python3 dev/m3-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2
python3 dev/desktop-features-test.py /tmp/m0-cli/node_modules/.bin/opencode2
```

The system CLI (2.3.2) failed the protocol version assertion. Both scripts
passed with the isolated real 2.2.6 sidecar and test services. These are
legacy checks. M0 used synthetic data only. No live M0
session, LiteLLM or gateway test was attempted.

## M0 passed

- Upstream example and standalone native app launched. Native scroll and
  drag selection confirmed in a temporary wrapper around the clean build.
- Standalone metadata, duplicate inspection, formatting, check and strict
  Clippy passed. Both tests passed in both checkouts. The tool output was
  212.0 °F, scroll offset changed from 869 to 689 and the selected text
  included “Multiply”. See [capture commands and results](embedding.md#acceptance-evidence).
- Root formatting, strict Clippy and ShellCheck passed. Root tests passed
  206 with one ignored GitHub release-feed test.
- No open M0 blocker. Apple ld warned about compact unwind size in debug
  builds. The upstream example also warned about StickyClamp visibility.
