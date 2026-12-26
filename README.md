# Rune Workbench

Standalone macOS desktop client for OpenCode 2.x built with **Rune**, embedding
OpenCode's `session-view` timeline and `opencode-kit` directly. The legacy GPUI
client has been removed.

It is a **pure client**: the OpenCode server owns sessions, canonical
transcripts, tools, MCP connections, permissions, and LiteLLM routing. Keep all
gateway credentials on the server side (see
[docs/examples/opencode-litellm.example.json](docs/examples/opencode-litellm.example.json)).

## Pinned versions

- OpenCode snapshot: `749499592f03a9d566f94e3a5feadb7f13cef7a8` (verified against `@opencode/cli@2.2.6`)
- Rune: `https://github.com/anomalyco/rune` at `591bc516d500b169855c176a50eab40f38c11dec`
- Rust: `1.99.1` (`workbench/rust-toolchain.toml`)
- `ureq`: locked at `=3.5.0` (see [docs/embedding.md](docs/embedding.md))

## Run

Run from `workbench/`:

```sh
# Local fixture mode (no server needed)
cd workbench
cargo run --locked

# Auto-discover a running local OpenCode 2.x server
WORKBENCH_SERVER=discover cargo run --locked

# Connect to an explicit loopback server
WORKBENCH_SERVER=http://127.0.0.1:4096 \
OPENCODE_SERVER_PASSWORD=your-password \
WORKBENCH_PROVIDER=litellm \
cargo run --locked
```

Headless screenshot / element-tree capture:

```sh
cd workbench
cargo run --locked -- --snap /tmp/workbench.png --tree /tmp/workbench.json --size 1080x720 --scale 2
```

## Shortcuts

- `⌘N` New session · `⌘K` Session search · `⌘M` Model selector · `⌘L` Focus composer
- `Enter` Send · `Shift+Enter` Newline · `Escape` Close overlay / model menu / search

## Verification

```sh
cd workbench
cargo fmt --all -- --check
cargo check --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings

# From the repo root against pinned opencode 2.2.6
python3 dev/m3-protocol-test.py /path/to/opencode2 --workbench --stream
python3 dev/m4-protocol-test.py /path/to/opencode2
python3 dev/m6-protocol-test.py /path/to/opencode2
```

## Docs

- [docs/embedding.md](docs/embedding.md) — M0 standalone embedding evidence and `ureq =3.5.0` pin
- [docs/protocol.md](docs/protocol.md) — OpenCode 2.2.6 routes, streaming, M3/M4/M6 contracts
- [docs/progress.md](docs/progress.md) — milestone status, evidence, and open live/pilot checks
