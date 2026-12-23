# 001 · Repository setup (2026-12-23)

## Asked

User (to banjang - m710q): "Modan3 repo 하고 세션 만들어줘. Modan2 를 from scratch, Rust 로
재작성하는 프로젝트야. 3D visualization 을 제외하면 크게 문제될 점은 없겠지. 데스크탑 가이드라인
따라서 repo 기본 세팅 해주고."

## Done

- `jikhanjung/Modan3` created **private** (Modan2 is public; visibility left for the user to flip).
- Cargo workspace: `modan3-core` (no GUI, ever) and `modan3` (binary, `--version` only for now).
- Toolchain pinned to 1.100.1 (`rust-toolchain.toml`), MSRV 1.85 (edition 2024). rustup was
  installed on m710q for this (`~/.cargo`, `~/.rustup`; `.bashrc`/`.profile` source `~/.cargo/env`).
- Lints: `unsafe_code = forbid`, clippy `all` + `unwrap_used`/`expect_used` warnings; CI denies warnings.
- Identifiers in `identity.rs`: vendor PaleoBytes (guides/branding.md §1 puts Modan2 there),
  app Modan3, bundle id `com.paleobytes.modan3`, a new installer AppId GUID.
- Panic hook in `main.rs` (desktop/code-quality.md §3).
- Version single source in the workspace `Cargo.toml`; test checks the binary output and a
  CHANGELOG section.
- CI `test.yml`: 3 OS × {MSRV, pinned} smoke (test + run binary), lint, `cargo audit`.
- `.guides` symlink (gitignored), `AGENTS.md` → `CLAUDE.md`, MIT licence like Modan2.
- Mapping of the desktop checklist to Rust and the deliberately-skipped items: `docs/desktop-adoption.md`.

## Checked

- Locally (m710q, Linux): `cargo fmt --check`, `cargo clippy --all-targets -D warnings`,
  `cargo test --workspace`, and the same tests with the MSRV toolchain.

## Left

- Decisions in `TODOs.md`: GUI toolkit, 3D approach, Modan2 data compatibility.
- First CI run on Windows/macOS; branch protection after it is green.
