# Modan3

A from-scratch rewrite of [Modan2](https://github.com/jikhanjung/Modan2), the desktop
application for geometric morphometrics, in Rust.

**Status:** repository skeleton. No GUI or analysis code yet.

## Layout

| Path | What |
|---|---|
| `crates/modan3-core/` | Data model, file formats and analyses, without any GUI |
| `crates/modan3/` | The desktop application binary |
| `docs/` | Design notes; `docs/desktop-adoption.md` maps the desktop guidelines to this repo |
| `devlog/` | Work log |
| `CLAUDE.md` | Instructions for contributors and coding agents |

## Build

Install Rust with [rustup](https://rustup.rs); the toolchain version is pinned in
`rust-toolchain.toml` and selected automatically.

```sh
cargo test --workspace
cargo run -p modan3 -- --version
```

## License

MIT. See `LICENSE`.
