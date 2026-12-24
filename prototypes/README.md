# GUI prototypes

egui and Tauri side by side, until one hits a wall (devlog P01 §0). Both show the same three screens
(specimens, landmarks, shape space) as `docs/design.md` describes them, with the same invented
trilobites from `demo/`, and call the same `modan3-core` functions. Nothing is saved. They are
outside the main workspace: own lockfiles, Rust 1.95 or newer, built only by the release workflow.

`fonts/` holds IBM Plex Sans KR and IBM Plex Sans (SIL Open Font License, `OFL.txt`), taken from the
official packages and only unpacked from WOFF.

```sh
cd prototypes/egui  && cargo run --release -- path/to/mesh.obj
cd prototypes/tauri && cargo run --release -- path/to/mesh.obj
```

The mesh opens beside the demo data as "연 파일".

Linux packages (Ubuntu): egui on X11 needs `libxkbcommon-x11-0`; building Tauri needs
`pkg-config libwebkit2gtk-4.1-dev`.

## To check on each OS

[TESTING.md](TESTING.md), which also ships in the archives as `README.txt`.

## Packaging

`package.sh VERSION OUT_DIR` builds both for the current OS and packs them; `smoke.sh ARCHIVE
SCREENS_DIR` unpacks the archive and runs each program with `--self-test DIR`, which goes through
the screens, saves what was drawn and fails if something is missing, such as the surface in a 3D view. `.github/workflows/release.yml`
runs both on the three OSes. The self-test does not cover typing Korean.
