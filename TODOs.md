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
- **Visibility:** created private (2026-12-23). Modan2 is public; make public when ready.

## Setup still to do

- Devlog P01 M0: run both prototypes on real Windows, macOS and Linux desktops
  (`prototypes/TESTING.md` checklist). So far they have run on CI machines only: no GPU, no high-DPI
  screen, no typed Korean.
- Property tests (`proptest`) for the TPS and OBJ parsers. OBJ polygons with more than 4 corners are
  still split as if convex.
- nalgebra 0.33's SVD returns wrong vectors for some rank-deficient matrices; `pca` and `procrustes`
  avoid it. Do not use it for CVA or MANOVA without checking.
- EFA with full normalization: where the even harmonics are weak, the half-turn choice depends on the
  order of the specimens. Look for an order-independent reference.
- Devlog P01 M2: missing-landmark estimation, Bookstein, CVA, MANOVA. Compare EFA with an
  independent implementation (e.g. R Momocs).
- Devlog P01 M3: implement the schema of devlog P02.
- Branch protection on `main` requiring the `test` workflow, once CI is green.
- File locations (desktop/file-locations.md): config/data/log directories via the `directories`
  crate with the vendor segment joined manually, once there is something to store.
- Installers (Windows per-user installer, macOS DMG, Linux AppImage) with the GUI; releases for now
  carry plain archives of the prototypes. The AppImage must bundle `libxkbcommon-x11`.
- Before a public release: third-party licence texts for the crates in the binaries, and
  permission to ship the Phacops data that the prototypes embed.
