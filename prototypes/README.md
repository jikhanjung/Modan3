# GUI prototypes

egui and Tauri side by side, until one hits a wall (devlog P01 §0). Both show the same three screens
(specimens, landmarks, shape space) as `docs/design.md` describes them, and call the same
`modan3-core` functions. What is changed in an imported library is saved into a copy of it; the invented
example is not saved. They are outside the main workspace: own lockfiles, Rust 1.95 or newer, built only by
the release workflow.

- `study/`: what the screens show, without any GUI: sets of specimens with their analysis, pictures and
  models, the import of a Modan2 library, the changes of tables and the saving. Whatever both need belongs
  here, or in the core.
- `demo/`: the invented trilobites.
- `egui/`, `tauri/`: the windows.

An imported library is copied to `PaleoBytes/Modan3 prototype` in the local data folder of the user, not
where Modan3 itself will keep its library, and both prototypes share it. `MODAN3_PROTOTYPE_DATA` names
another folder. In it, `copy-N` with the highest number is the copy that opens. The next import makes a new
one; an earlier one is removed once no program shows it, unless something was changed in it (then it has a
file `changed` and stays). `copy-N.lock` is held by every program that shows the copy, `copy-N.writer` by the
one that may change it. Up to 0.0.1-alpha.5 the copies were called `library-N` and changes were not saved.

`fonts/` holds IBM Plex Sans KR and IBM Plex Sans (SIL Open Font License, `OFL.txt`), taken from the
official packages and only unpacked from WOFF.

```sh
cd prototypes/egui  && cargo run --release -- [path/to/Modan2.db | path/to/mesh.obj]
cd prototypes/tauri && cargo run --release -- [path/to/Modan2.db | path/to/mesh.obj]
cd prototypes/study && cargo run --release --example look -- SHELF [path/to/Modan2.db]
```

A library is imported, a mesh opens beside the demo data as "연 파일". `look` imports a library into the
folder `SHELF` and lists what is in it, without a window.

Real libraries are private and this repository is public: no names, values or pictures of them in
code, tests, documents or commit messages.

Linux packages (Ubuntu): egui on X11 needs `libxkbcommon-x11-0`; building Tauri needs
`pkg-config libwebkit2gtk-4.1-dev`.

## To check on each OS

[TESTING.md](TESTING.md), which also ships in the archives as `README.txt`.

## Packaging

`package.sh VERSION OUT_DIR` builds both for the current OS and packs them; `smoke.sh ARCHIVE
SCREENS_DIR` unpacks the archive and runs each program with `--self-test DIR Modan2.db`, which imports the
small library of the core's tests, goes through the screens, saves what was drawn and fails if something
is missing, such as the surface in a 3D view. `.github/workflows/release.yml` runs both on the three
OSes. The self-test does not cover typing Korean and the file dialog.
