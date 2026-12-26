# Engineering boundaries

ocdesk is a pure OpenCode 2.x macOS client built with
Rune, embedding OpenCode's `session-view` and `opencode-kit`. Do not implement
server agent logic or store gateway credentials in the desktop client.

- Keep pinned OpenCode (`749499592f03a9d566f94e3a5feadb7f13cef7a8`), Rune
  (`591bc516d500b169855c176a50eab40f38c11dec`), Rust (`1.99.1`), and
  `ureq =3.5.0` in sync across `Cargo.toml`, `Cargo.lock`,
  `rust-toolchain.toml`, and `.github/workflows/ci.yml`.
- Keep modules focused and readable (avoid large monoliths). UI lives under
  `src/ui/` (`mod.rs`, `sidebar.rs`, `permission.rs`, `plan.rs`, `tools.rs`,
  `review.rs`, `inspector/`, `settings/`, `model_picker.rs`,
  `composer_popovers.rs`, `automations.rs`).
- Keep network I/O off the UI thread. Fence reads by `(generation, project,
  session)` and keep mutations on the connection's write channel.
- Never log credentials, raw `/api/model` responses (which echo server provider
  `settings`), prompts, tool payloads, or authorization headers.
- Never fall back to another provider or old model after a failed model switch.
  Surface sanitized `model_error` banners using HTTP status codes and
  structured `error.type` values.
- Pending permissions (`src/permissions.rs`) support **Allow once**
  (`once`) and **Deny** (`reject`) only. Never infer approval from closing a
  dialog, switching sessions, or disconnecting; map `404` to `Failure::Stale`.
- Plan payloads (`src/plan_view.rs`) validate version (`1`), size
  (`<= 16 KiB`), schema, allowlisted actions, and `session_id` ownership;
  keep unsent edits local and submit through the ordinary prompt and permission
  flow.

# Verification

From the repository root:
- `cargo fmt --all -- --check`
- `cargo check --locked`
- `cargo test --workspace --locked`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`

Against pinned OpenCode `2.2.6`:
- `python3 dev/m3-protocol-test.py /path/to/opencode2 --workbench --stream`
- `python3 dev/m4-protocol-test.py /path/to/opencode2`
- `python3 dev/m6-protocol-test.py /path/to/opencode2`

Distinguish fixture, headless, native, and live gateway results; never claim a
live gateway test passed using fixtures.
