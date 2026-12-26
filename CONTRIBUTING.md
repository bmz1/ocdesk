# Contributing to Rune Workbench

Thanks for your interest! Bug reports, fixes and small focused features are
all welcome.

## Setup

Install the Rust toolchain from `workbench/rust-toolchain.toml` and
`@opencode/cli@2.2.6` for the protocol harnesses. No provider API key is
needed: `dev/mock_llm.py` and `dev/workbench_mcp.py` run deterministically
against a temporary OpenCode server.

## Checks

Run these before opening a PR:

```sh
cd workbench
cargo fmt --all -- --check
cargo check --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings

# From the repo root (needs pinned opencode 2.2.6)
python3 dev/m3-protocol-test.py /path/to/opencode2 --workbench --stream
python3 dev/m4-protocol-test.py /path/to/opencode2
python3 dev/m6-protocol-test.py /path/to/opencode2
```

## Pull requests

- Keep PRs focused and modules small.
- Keep `workbench/Cargo.lock` locked (especially `ureq =3.5.0`).
- For UI changes, include screenshots.
- Never commit credentials, real gateway hosts, or raw `/api/model` logs.

By contributing you agree that your contributions are licensed under the
[MIT License](LICENSE).
