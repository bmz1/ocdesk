# Rune Workbench · M6 automated checks passed (M3–M5 live/pilot items pending)

Base ocdesk `7508c9472703dd4a87f6f24ff53c5a75642ed629`, M2 `9c62fb4`, M3 `bb5fd86`,
M4 `4e77066`. Branch: `feat/rune-workbench-m6`; pre-existing deleted
`docs/*` files, `docs/rune-workbench-plan.md`, and `mise.toml` preserved
untouched. Standalone workspace: `workbench/`. See
[embedding evidence](embedding.md) and [protocol notes](protocol.md).

- OpenCode dev snapshot `749499592f03a9d566f94e3a5feadb7f13cef7a8`
- Rune `https://github.com/anomalyco/rune` at `591bc516d500b169855c176a50eab40f38c11dec`
- Rust 1.99.1 (58cf8f9c3), macOS 27.2.1 arm64, SDK 27.3
- Resolved blocker. A net-trust-only crate reproduced E0433 with ureq 3.6.0.
  `cargo update -p ureq --precise 3.5.0` matched upstream and passed
  `cargo check` in isolation. Keep the lockfile when rebuilding.

## Optional M6 · Pi Roam-style interactive views

Status: **automated checks and real OpenCode 2.2.6 harness passed**.

- **rune-parts inspection** (`74949959`,
  `packages/desktop/crates/rune-parts/src/{catalog,view}.rs`): parses
  ```` ```ui ```` fences into 18 static catalog parts; `toggle`, `button`, and
  `field` (`view.rs:254-273`) have no callbacks, state, IDs, or submission
  events. `session-view::genui` renders them read-only.
- **Changes**:
  - [plan_view.rs](../workbench/src/plan_view.rs): Versioned
    ```` ```workbench-plan ```` JSON parser (`version == 1`), capped at 16 KiB,
    `1..=50` tasks, unique ASCII IDs (`<= 64` chars), sanitized titles/details
    (`<= 240` chars), allowlisted `allowed_actions` (`reorder`, `submit`),
    `session_id` ownership check, and plain-text fallback for unsupported
    versions / oversized / invalid payloads. Nested fences inside outer code
    blocks are ignored. Unsent edits stay local across same-revision refreshes;
    stale revisions and duplicate submissions are rejected; `reconcile` restores
    submitted order from the canonical user prompt permutation and locks as
    `Submitted`.
  - [main.rs](../workbench/src/main.rs), [sessions.rs](../workbench/src/sessions.rs),
    [turn.rs](../workbench/src/turn.rs): Fixed Rune task editor (`↑`/`↓`
    reorder, `Submit reviewed plan`, `Show/Hide plan` toggle) routing follow-up
    actions through OpenCode's ordinary prompt and M4 permission flow.
  - Harness: [m6-protocol-test.py](../dev/m6-protocol-test.py),
    `WORKBENCH_M6_PLAN=1` gate in [mock_llm.py](../dev/mock_llm.py), and
    [verification/m6.rs](../workbench/src/verification/m6.rs).
- **Evidence**:
  - From `workbench/`: `cargo fmt --all -- --check`, `cargo check --locked`,
    `cargo clippy --workspace --all-targets --locked -- -D warnings`, and
    `cargo test --workspace --locked` passed (`20 passed; 0 failed; 6 ignored`).
  - From root: `python3 dev/m6-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2`
    passed (6.39s): received plan, reordered locally to `[t2, t3, t1]`,
    submitted once (duplicate rejected), follow-up `devmcp.confirm_action`
    triggered `permission.asked` and executed once on `Allow once`, agent
    echoed the edited order, and a fresh `Sessions` client reopened the session
    with `[t2, t3, t1]` restored and locked as `Submitted`.
  - Regression: `python3 dev/m4-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2`
    passed; `py_compile` passed across all 6 Python harness scripts; secret scan
    reported `no secrets found`.
- **Exceptions**: Apple `ld` emits the existing compact-unwind debug warning.
  `shellcheck` is not installed locally (no `.sh` files modified). Only
  fixture/mock inference was used; live LiteLLM gateway verification (M3),
  internal-tester walkthrough / live company MCP (M4), and M5 packaging remain
  pending.
- **Next smallest task**: Start M5 packaging prep (1,000-message benchmark,
  persistence/Keychain, signed macOS `.app` bundle, and install/rollback docs).

## M4 · Tool interactions and daily use

Committed on `feat/rune-workbench-m4` (`4e77066`). Automated checks and
`dev/m4-protocol-test.py` passed (`17 passed; 0 failed; 5 ignored`);
internal-tester walkthrough, approved dev MCP server, and live LiteLLM gateway
verification remain pending.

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
