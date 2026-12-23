# GUI prototypes

egui and Tauri side by side, until one hits a wall (devlog P01 §0). Both show the same four tabs
and call the same `modan3-core` functions. They are outside the main workspace: own lockfiles,
Rust 1.95 or newer, built only by the release workflow.

```sh
cd prototypes/egui  && cargo run --release -- path/to/mesh.obj
cd prototypes/tauri && cargo run --release -- path/to/mesh.obj
```

Without a file they show a sphere (egui) or a cube (Tauri).

Linux packages (Ubuntu): egui on X11 needs `libxkbcommon-x11-0`; building Tauri needs
`pkg-config libwebkit2gtk-4.1-dev`.

## To check on each OS

[TESTING.md](TESTING.md), which also ships in the archives as `README.txt`.

## Packaging

`package.sh VERSION OUT_DIR` builds both for the current OS and packs them; `smoke.sh ARCHIVE
SCREENS_DIR` unpacks the archive and runs each program with `--self-test DIR`, which goes through
the tabs, saves what was drawn and fails if the 3D views stay empty. `.github/workflows/release.yml`
runs both on the three OSes. The self-test does not cover typing Korean.
