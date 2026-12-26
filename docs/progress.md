# Rune Workbench · M1 passed

Base ocdesk `7508c9472703dd4a87f6f24ff53c5a75642ed629`. The GPUI app and
pre-existing working tree changes are untouched. The standalone workspace
is under `workbench/`. See [embedding evidence](embedding.md) for source
links, host contract, screenshots and dependency reproduction.

- OpenCode dev snapshot `749499592f03a9d566f94e3a5feadb7f13cef7a8`
- Rune `https://github.com/anomalyco/rune` at `591bc516d500b169855c176a50eab40f38c11dec`
- Rust 1.99.1 (58cf8f9c3), macOS 27.2.1 arm64, SDK 27.3
- Resolved blocker. A net-trust-only crate reproduced E0433 with ureq 3.6.0.
  `cargo update -p ureq --precise 3.5.0` matched upstream and passed
  `cargo check` in isolation. Keep the lockfile when rebuilding.

## M1 · Read a live session

Base `7c3417e`. Same pins as M0, with direct ureq 3.5.0 and base64
0.23.1 already present in the lockfile. [Protocol and launch guide](protocol.md).
From `workbench/` use `WORKBENCH_SERVER=http://127.0.0.1:4096 cargo run --locked`
with the actual port. Discovery is opt-in. Unset means local M0 fixture.

- Workbench passed `cargo fmt --all -- --check`, `cargo check --locked`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo build --locked` and `cargo test --workspace --locked` (5 passed,
  1 opt-in test run separately). Same debug linker warning as M0.
- Real server, deterministic model, headless Rune. From the root,
  `python3 dev/m3-protocol-test.py /tmp/m0-cli/node_modules/.bin/opencode2 --workbench`
  passed against 2.2.6. A server-created session opened automatically.
  All four message IDs matched in order, as did shell tool ID and exact
  output. Drag selection found the server prompt in the rendered view.
- Synthetic loopback tests. Alpha and Beta shared a title across pages.
  Beta remained visible after delayed Alpha arrived. Returning to Alpha
  via an empty project ignored the old Alpha 401. Retry, incompatible
  version, unauthorized, offline, empty projects and URL rejection passed.
- Root fmt, check, strict Clippy, ShellCheck and desktop feature commands
  below passed. `cargo test --workspace --locked` passed 206, one ignored.
- No M1 blocker. Both explicit and discovery reads passed. Discovery used
  a temporary registration for the real server with no password in the
  client environment. Isolating XDG_STATE_HOME only in the test binary
  resolved a mise trust error. Native live mouse input was not tested.
  No gateway verification. In-flight obsolete reads may finish.
- Next action for M2 is to trace prompt admission and SSE reconciliation
  at the same pins before implementing send, stream and cancellation.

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
