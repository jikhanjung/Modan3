# TODOs

Open items only. Delete an item when it is done (record it in the devlog).

## Decisions (user)

- **GUI toolkit.** Candidates: egui/eframe (immediate mode, simple, wgpu), iced, Slint, Qt bindings
  (cxx-qt), Tauri (web UI). Criteria: native-feeling tables and trees for object/landmark lists,
  image canvas with precise landmark placement, high-DPI, Korean IME/fonts, 3-OS packaging.
- **3D visualization** (the expected hard part): OBJ/PLY mesh display with landmarks on the
  surface, picking, rotation. Options: wgpu directly, three-d, Bevy (heavy), kiss3d. Decide
  together with the GUI toolkit so the 3D view embeds in it.
- **Data compatibility with Modan2:** read Modan2's SQLite database as-is, import/export only,
  or a new format with a one-way importer.
- **Visibility:** created private (2026-12-23). Modan2 is public; make public when ready.

## Setup still to do

- Feature inventory from Modan2 (`../Modan2`): datasets, objects, landmarks/semilandmarks/curves,
  wireframes, Procrustes (GPA, Bookstein, resistant fit), PCA/CVA/MANOVA, plots, import/export
  formats (TPS, NTS, Morphologika, X1Y1, EggShell, OBJ/PLY). Turn it into a milestone plan (P01).
- Branch protection on `main` requiring the `test` workflow, once CI is green.
- File locations (desktop/file-locations.md): config/data/log directories via the `directories`
  crate with the vendor segment joined manually, once there is something to store.
- Packaging and release workflows (tag-driven), with the GUI.
