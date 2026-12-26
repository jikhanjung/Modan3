# TODOs

Open items only. Delete an item when it is done (record it in the devlog).

## Decisions (user)

Decided so far (devlog P01 §0, 2026-12-23): egui and Tauri prototypes side by side until one hits a
wall; own database with a newly designed schema and a read-only Modan2 importer.

- **GUI toolkit.** Candidates: egui/eframe (immediate mode, simple, wgpu), iced, Slint, Qt bindings
  (cxx-qt), Tauri (web UI). Criteria: native-feeling tables and trees for object/landmark lists,
  image canvas with precise landmark placement, high-DPI, Korean IME/fonts, 3-OS packaging.
- **3D visualization** (the expected hard part): OBJ/PLY mesh display with landmarks on the
  surface, picking, rotation. Options: wgpu directly, three-d, Bevy (heavy), kiss3d. Decide
  together with the GUI toolkit so the 3D view embeds in it.

## Setup still to do

- Devlog P01 M0: run both prototypes on real Windows, macOS and Linux desktops
  (`prototypes/TESTING.md` checklist). Both open on the user's Windows 11 since alpha.2 (devlog 006),
  and import a Modan2 library there without a noticeable wait (devlog 008). Not reported yet: macOS and
  Linux desktops, a high-DPI screen, typed Korean, large models on a real graphics card, and whether a
  specimen still seems to deform when it is turned in perspective (if so, look at the light next).
- With the next specimen in space, egui goes back to the first direction and 100 %, while Tauri keeps
  direction, zoom and place. Decide which, write it into `docs/design.md` and make both follow it.
- A curve is drawn as a smooth line through the points of its trace, but its semi-landmarks lie on the straight lines
  between them (`curve.rs` in the core). With few points they stand visibly beside the line. Decide which of the two is
  the curve; the core and both prototypes have to agree, and the results change with it.
- Tauri prototype: the first look at the shape space takes 0.15 to 0.2 s, a little over the goal of 0.15 s.
- egui prototype: when eframe moves to wgpu 31, whose Vulkan no longer crashes in older Intel drivers on
  Windows, look again at the order in `prototypes/egui/src/start.rs` (devlog 006).
- Property tests (`proptest`) for the TPS and OBJ parsers. OBJ polygons with more than 4 corners are
  still split as if convex.
- nalgebra 0.33's SVD returns wrong vectors for some rank-deficient matrices; `pca` and `procrustes`
  avoid it. Do not use it for CVA or MANOVA without checking. nalgebra 0.35 is possible since the MSRV
  is 1.89: try whether its SVD is right.
- EFA with full normalization: where the even harmonics are weak, the half-turn choice depends on the
  order of the specimens. Look for an order-independent reference.
- Devlog P01 M2: missing-landmark estimation, Bookstein, CVA, MANOVA. Compare EFA with an
  independent implementation (e.g. R Momocs).
- Devlog P01 M3, what is left after devlog 004: backup and restore of a whole library, settings and
  file locations, reduced working copies of large pictures, moving specimens between datasets, a
  command that removes files no specimen refers to (left when the program is killed during an import).
- Warn when a semi-landmark lies almost on a landmark (an odd number on a symmetrical edge with a landmark
  at its middle): two points that close fold the deformation grid. Found with the demo data.
- Results that Modan2 has saved are counted but not taken over. Decide whether to show them, to compute
  them again, or to say so when a library is imported.
- Saving in the prototypes (devlog 010): not tried yet in the real Tauri window, on macOS (Cmd+Q, quitting from the
  Dock, logging out) and on a network drive. A window that may only look does not take over when the other one closes.
- Before the real GUI: a text that is refused when the window closes (a name of a variable that exists already) is
  dropped without a word. An error code for a full disk in the core instead of comparing the text of SQLite.
- What has been changed is in the analysis only after the next start of the prototypes.
- Copies that were put aside because of changes (devlog 010) cannot be removed in the prototypes, and each holds all
  pictures and models. Changes exist only in the copy on that computer until there is a backup or an export.
- Editing the table (devlog 009): not tried yet with a real Korean input method, with a real spreadsheet on the
  other side of the clipboard, and in the web views of Windows and macOS.
- Specimens with a missing landmark: Modan2 estimates it, Modan3 leaves the specimen out, so the components
  of such a set differ (devlog 007). Goes with missing-landmark estimation (M2).
- `data` of a long-used Modan2 holds files that no specimen refers to. The import leaves them out
  silently; the real importer should say how many.
- Messages of the core are English. Warnings of an import are data now (`ImportWarning`); errors (`Error`)
  are still told apart by their text in `prototypes/study/src/shelf.rs`. Give them kinds before the real GUI.
- The tables that refer to specimens (`sqlite_sequence`): a later migration that rebuilds a table with
  `AUTOINCREMENT` must carry its counter over (comment in `schema.sql`).
- Branch protection on `main` requiring the `test` workflow, once CI is green.
- File locations (desktop/file-locations.md): config/data/log directories via the `directories`
  crate with the vendor segment joined manually, once there is something to store.
- Installers (Windows per-user installer, macOS DMG, Linux AppImage) with the GUI; releases for now
  carry plain archives of the prototypes. The AppImage must bundle `libxkbcommon-x11`.
- Third-party licence texts for the crates in the binaries, soon: the repository is public since
  2026-12-24, and with it the archives of both pre-releases, which lack them.
- The Phacops coordinates in `tests/fixtures` (and in the programs of `v0.0.1-alpha.1`) are the same file as in
  the public Modan2 repository. Ask whoever measured them whether that is all right, for both.
