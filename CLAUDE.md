# Modan3

Modan3 is a from-scratch rewrite of [Modan2](https://github.com/jikhanjung/Modan2) (desktop
geometric morphometrics, Python + PyQt) in **Rust**. It is not a port: the code is written
anew, but Modan2 is the behavioural reference for features, file formats and analyses.
The sibling checkout `../Modan2` is where to read how something works today.

Stack: Rust (edition 2024), Cargo workspace. GUI toolkit and 3D rendering are **not chosen
yet** (see `TODOs.md`); do not add a GUI dependency before that decision is recorded in the
devlog.

Layout:

- `crates/modan3-core/`: data model, storage (`library/`, SQLite), file formats, analyses. **No GUI
  dependency, ever**, so everything here is tested headless on all three OSes.
- `crates/modan3/`: the desktop binary. Today it only answers `--version`.
- `prototypes/`: egui and Tauri side by side until one hits a wall (devlog P01 §0). Separate
  workspaces, so their dependencies and Rust version do not touch the main one. Logic goes in core.
  `prototypes/study` holds what both show, without a GUI, and imports Modan2 libraries for them;
  `prototypes/demo` makes the invented specimens. Real libraries of users are private and this
  repository is public: nothing of them in code, tests, documents or commit messages.
- `docs/design.md`: how screens look and behave. Follow it when changing the GUI.
- `devlog/`, `docs/`, `TODOs.md`, `CHANGELOG.md`.

## Guides

Read `.guides/desktop/README.md` (and `.guides/new-repo.md`, `.guides/branding.md`). `.guides`
is a symlink to the sibling `../devdocs/guides`; if it looks empty or missing, the devdocs
checkout is absent, not the guides. The guides are written for Python + Qt; how each rule maps
to Rust here, and what is deliberately not done, is in `docs/desktop-adoption.md`.

## Rules

- **Identifiers** (vendor `PaleoBytes`, app `Modan3`, bundle id, installer AppId) live only in
  `crates/modan3-core/src/identity.rs`. They are keys, not labels: never change them after the
  first release. The AppId is deliberately different from Modan2's so both can be installed.
- **Version** lives only in the root `Cargo.toml` (`[workspace.package] version`). Bumping it
  requires a matching `## [x.y.z]` section in `CHANGELOG.md` (a test enforces this).
- Before pushing: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. CI runs the same on Linux, Windows and macOS with the MSRV and the
  pinned toolchain; a red leg on any OS is a blocker.
- `unsafe` is forbidden workspace-wide. Library code returns errors; no `unwrap`/`expect`
  outside tests.
- Toolchain is pinned in `rust-toolchain.toml`; rustup picks it up automatically. No Python
  venv is needed (if Python tooling is ever added, it goes in `~/venv/Modan3`, guides/python-env.md).
- Modan2 user data must stay readable: when a file format or database is implemented, add a
  test that reads a real Modan2 file (small fixtures only, committed under `tests/fixtures/`).

## Records

- Documents are written in Korean or English as the user prefers; devlog file names in English.
- `devlog/`: one entry per meaningful step, quoting the user's decisions. Naming and index in
  `devlog/README.md`.
- `TODOs.md`: open items only; delete finished ones.
- Secrets: none yet. If signing keys or tokens appear, they live in GitHub Actions secrets or a
  local gitignored `.env`, never in the repo or in printed output.

## Push and release

The user pushes and releases, or asks a session to. To release: bump the version, run
`cargo update -p modan3-core` in `prototypes/egui`, `prototypes/study` and `prototypes/tauri`
(their lockfiles record it; a test checks them), move the CHANGELOG `[Unreleased]` notes into its
section, push a `release/<version>` branch (`.github/workflows/release.yml` builds and starts
everything without publishing), then push the annotated tag `v<version>`, which publishes; a
version with `-` becomes a pre-release. For now it ships the two GUI prototypes
(`prototypes/package.sh`). Installers (Windows, macOS, AppImage) come with the GUI.
