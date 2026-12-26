# M0 · Embedding the OpenCode timeline

The [standalone workspace](../workbench/Cargo.toml) has one binary. Run it from
`workbench/` with `cargo run --locked`. The sidebar and all six conversion
turns are local fixtures. There is no session discovery or inference.

## Source and build boundary

Test platform was Apple Silicon, macOS 27.2.1, Apple macOS SDK 27.3
(`xcrun --sdk macosx --show-sdk-version`), Rust 1.99.1 and Metal.
These are tested versions, not minimum versions. The upstream
[workspace][desktop], [architecture][arch], [manifest][manifest],
[lockfile][lock] and [toolchain][rust] agree on the separation of the
desktop shell from the embeddable view and its model. The [example][example]
uses the [story host][story] and [fixture parser][fixture]. Its native dev
dependencies enable Metal. Only the separate open_bench example requires
the open-bench feature.

Direct dependency tree (use `cargo tree --locked --depth 1` for versions)

```text
rune-workbench
├── opencode-kit        OpenCode transcript and parser
├── rune                native runtime, metal-backend
├── rune-kit-core       delegate_view_state! references rune_kit::math::Client
├── rune-knobs          TimelineHost settings
├── rune-theme-opencode Inter and OpenMono
├── serde_json          synthetic message page
└── session-view        OpenCode timeline, also uses opencode-kit and opencode-ui
```

All OpenCode crates resolve to [74949959][desktop] and all Rune crates to
[591bc516][rune]. Cargo reports rune-i18n twice for build and runtime use
with one package identity. getrandom has three versions (0.2, 0.3 and 0.4).
Neither opencode-desktop nor libmimalloc-sys appears in the graph, so
the upstream vendored allocator patch is unnecessary. The [view build
script][build] declares a cfg, [opencode-ui][ui] reads theme data from
apps/desktop/assets within the Git checkout and [i18n][i18n] handles
locale assets. No shell code or local asset paths were added.

## Host contract

[Workbench](../workbench/src/main.rs) implements [TimelineHost][host] with
knobs, clock, now_ms, active_session_id and with_transcript. The last
borrows the same parsed transcript for virtual rows only for the matching
session. delegate_view_state! supplies disclosure, media, copy, jump and
other state accessors. Setup passes Rune's waker to ViewState, poll advances
the clock and calls session_view::poll. The root sets device scale, renders
read_only alongside the sidebar and mounts overlays. Escape closes diagrams.

## Dependency reproduction

In a temporary `cargo new --bin repro` project, keep the empty main and add
only the following dependency under `[dependencies]`.

```toml
net-trust = { git = "https://github.com/anomalyco/opencode", rev = "749499592f03a9d566f94e3a5feadb7f13cef7a8" }
```

```sh
cargo update -p ureq --precise 3.6.0
cargo check --locked
cargo update -p ureq --precise 3.5.0
cargo check --locked
```

[net-trust][trust] references rustls::crypto::ring at line 302. The
ureq rustls feature switched from ring to aws-lc-rs in 3.6.0, leaving that
module disabled (E0433). Keep upstream's 3.5.0 in Cargo.lock until the
dependency declares its provider explicitly. Git resolution succeeded,
so no vendor checkout or upstream patch is needed.

[desktop]: https://github.com/anomalyco/opencode/tree/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/
[arch]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/ARCHITECTURE.md
[manifest]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/Cargo.toml
[lock]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/Cargo.lock
[rust]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/rust-toolchain.toml
[example]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/session-view/examples/read_only.rs
[story]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/session-view/examples/support/story.rs
[fixture]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/session-view/examples/support/fixture.rs
[host]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/session-view/src/host.rs
[build]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/session-view/build.rs
[ui]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-ui/build.rs
[i18n]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/opencode-i18n/build.rs
[trust]: https://github.com/anomalyco/opencode/blob/749499592f03a9d566f94e3a5feadb7f13cef7a8/packages/desktop/crates/net-trust/src/lib.rs#L302
[rune]: https://github.com/anomalyco/rune/tree/591bc516d500b169855c176a50eab40f38c11dec

## Acceptance evidence

The upstream read_only example launched. A clean Git checkout containing
only the standalone workspace built with its own target directory. The
macOS window showed the custom sidebar, user bubbles, tool rows, bold
answers and syntax-highlighted Rust. For native automation the same
executable was copied into a temporary .app wrapper. Scrolling up from
100 °C revealed the first −40 °C turn while the sidebar stayed fixed.
Dragging across “Multiply by 1.8 and add 32.” visibly highlighted it.

The following **headless fixture** capture and [compressed Rune tree](screenshots/rune-m0.json.gz)
were byte-identical between the clean checkout and working tree. Of 382
elements, sidebar occupies 220 × 720 and scroll-ses_temperature occupies
860 × 720. Reproduce from workbench with

```sh
cargo run --locked -- --snap /tmp/m0.png --tree /tmp/m0.json --size 1080x720 --scale 1
```

![Workbench sidebar and embedded session timeline](screenshots/rune-m0.png)
