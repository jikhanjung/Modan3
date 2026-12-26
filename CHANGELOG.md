# Changelog

All notable changes to Modan3 are recorded here. This file is the single source of
release notes (desktop/packaging-release.md §7). Versions follow SemVer with the pre-1.0
convention: breaking changes bump MINOR.

## [Unreleased]

## [0.0.1-alpha.6] - 2026-12-26

The sixth test build for choosing the GUI toolkit, still not an application to work with. What is changed in an
opened Modan2 library is now saved and is there again at the next start. The changes are only in the copy on this
computer, and there is no backup of it yet, so keep important work in Modan2. Please try closing the window in the
middle of something, and opening both programs side by side. `README.txt` in the archive says how to start the
programs and what else to look at. The programs are not code-signed, so Windows and macOS warn on first start.

### Added

- What is changed in an opened library is saved, in both prototypes: names, notes, variables and values,
  landmarks, curves and numbers of semi-landmarks. There is no button for it: every change, also undoing one,
  is written at once into the copy that the prototypes keep. The Modan2 library itself is still only read. The
  bar at the top says "저장됨" (saved). The invented example is not saved.
- If something cannot be written, for example because the disk is full, the window says so, goes on trying and
  asks before it closes. A text that is still being written goes in when the window closes.
- A copy with changes is no longer replaced by the next import. It is kept, and "따로 둔 자료" below the button
  opens it again.
- When both prototypes are open side by side, only the one that was started first can change the library. The
  other one shows it and says why it cannot.

### Changed

- The first start takes over the copy that an earlier version has made. Earlier versions do not find it any more.
- Correcting a note of several lines keeps its line breaks.
- An imported library appears when the hands rest for two seconds, so that nothing that is being typed or dragged
  lands in it.

### Fixed

- In the Tauri prototype, sets without a list of landmarks are read correctly when they have landmarks.
- A picture that could not be read for a moment is tried again.
- If the folder with the copy of a library cannot be read, the prototypes say so instead of showing only the example.
- In the Tauri prototype, a change of the table is not made twice when the web view has to ask a second time.

## [0.0.1-alpha.5] - 2026-12-26

The fifth test build for choosing the GUI toolkit, still not an application to work with. Variables such as
sex can now be edited: change the first screen to "표" (table) and write into the cells. Changes are still not
saved. Please try typing Korean into the cells, and copying to and from a spreadsheet. `README.txt` in the
archive says how to start the programs and what else to look at. The programs are not code-signed, so Windows
and macOS warn on first start.

### Added

- Variables (sex, locality and so on) can be edited in both prototypes. In the table every name, value and note
  is a cell as in a spreadsheet: type into it, fill several at once, copy and paste blocks from and to a
  spreadsheet. Values that a variable already has are suggested while typing.
- "변수 고치기" above the table adds, renames, reorders and removes the variables of a set.
- The values of the chosen specimen can also be edited beside its picture.
- Changes of the table can be undone and redone, separately from those of landmarks. As before, nothing is saved.

### Changed

- The table also shows the variable that groups the specimens, and pages through variables that do not fit.
- Marks and colours of groups stay the same while values are edited.

## [0.0.1-alpha.4] - 2026-12-25

The fourth test build for choosing the GUI toolkit, still not an application to work with. 3D views now
have a switch "직교 / 원근" (orthographic / perspective). Please open a 3D model, turn it in both, and say
whether its shape still seems to change. `README.txt` in the archive says how to start the programs and
what else to look at. The programs are not code-signed, so Windows and macOS warn on first start.

### Added

- 3D views can be switched between orthographic and perspective ("직교 / 원근" above the model). They start
  orthographic. The perspective is as strong as Modan2's at first, but does not change with the zoom.

### Fixed

- In the egui prototype, the place of a specimen in its set ("1 / 4") could disappear beside a long name.

## [0.0.1-alpha.3] - 2026-12-24

The third test build for choosing the GUI toolkit, still not an application to work with. Both
prototypes now open your own Modan2 library: press "Modan2 자료 열기…" on the first screen and choose
`Modan2.db`. The original is only read, a copy is made, and changes are not saved. `README.txt` in the
archive says how to start the programs, what to look at, and where the copy is. The programs are not
code-signed, so Windows and macOS warn on first start.

### Added

- Both prototypes open Modan2 libraries: "Modan2 자료 열기…", or `Modan2.db` on the command line. The
  library is copied and the original only read. Pictures, 3D models, variables, curves and wireframes of
  sets of any kind are shown, also sets with hundreds of landmarks or without pictures.
- An import can be stopped at any time and says what could not be taken over.

### Changed

- The result of a Modan2 import lists its warnings as data instead of English text.
- The prototypes say so if the superimposition did not converge.

## [0.0.1-alpha.2] - 2026-12-24

The second test build for choosing the GUI toolkit, still not an application to work with. The
archives hold the same three newly designed screens made twice, with egui and with Tauri. If the egui
one of alpha.1 did not open on your Windows computer, please try this one. `README.txt` in the archive
says how to start them, what to look at and what to send when a window does not open. The programs
are not code-signed, so Windows and macOS warn on first start.

### Added

- Library storage in the core: datasets, definitions of landmarks, curves and variables, specimens,
  attached pictures and 3D models, saved analyses, in SQLite with the files next to it. Several
  steps can be made one that happens completely or not at all.
- Import of Modan2 libraries of any age. The original is only read; files that cannot be read are
  left out and reported.
- Thin-plate splines and deformation grids; convex hulls and confidence ellipses for plots.

### Changed

- The two prototypes have been redesigned (`docs/design.md`): a contact sheet of the specimens, a
  landmark screen for photographs and 3D models with a loupe, and a shape space that bends the
  photograph to any place in the plot. Light and dark theme. They show invented trilobites; still
  nothing is saved.
- Building needs Rust 1.89 or newer (was 1.85).

### Fixed

- The egui prototype could end without a word before its window appeared. On Windows it now uses
  Direct3D 12 or OpenGL instead of Vulkan, which crashes in the drivers of older Intel graphics with
  this version of wgpu. When something goes wrong at the start, a dialog says what (on Linux with
  `zenity`), and `modan3-egui.log` in the temporary folder has the details.

## [0.0.1-alpha.1] - 2026-12-23

A test build for choosing the GUI toolkit, not an application to work with. The archives hold the
same four screens made twice, with egui and with Tauri. Please try typing Korean into the table and
turning a large OBJ mesh; `README.txt` in the archive says how to start them and what to look at.
The programs are not code-signed, so Windows and macOS warn on first start.

### Added

- GUI prototypes with egui and Tauri: outline editing with semi-landmarks and elliptic Fourier
  redraw, four linked 3D views with landmarks placed on the surface, an editable table, a PCA plot.
  Nothing can be saved.
- Core library: TPS reading (landmarks and curves), Procrustes superimposition, semi-landmarks,
  elliptic Fourier analysis, PCA, OBJ meshes and picking a point on their surface.
- Repository skeleton: Cargo workspace (`modan3-core` without GUI, `modan3` binary that only
  answers `--version`), pinned toolchain, lint settings, cross-platform CI, version consistency test.
- Release workflow: a version tag builds, starts and publishes the prototypes for Windows, macOS
  and Linux.
