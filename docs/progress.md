# Rune Workbench · M0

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

## Reproduce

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
legacy checks. Workbench used synthetic data only. No live Workbench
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
- Next action for M1 is to trace discovery, authentication and transcript
  calls in the pinned client and document them in docs/protocol.md.
