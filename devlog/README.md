# devlog

One file per meaningful step, written as it happens: what was asked (quote the user's
decision), what was done, what was checked, what is left.

Naming: `YYYYMMDD_{author}_{nnn}_{title}.md` for work, `YYYYMMDD_{author}_P{nn}_{title}.md` for
plans. `author` is the lower-case account name, `title` English snake_case, numbers per author.

## Index

- [20261223_jikhanjung_001_repo_setup.md](20261223_jikhanjung_001_repo_setup.md): repository created, skeleton per the desktop guidelines
- [20261223_jikhanjung_P01_feature_inventory_and_milestones.md](20261223_jikhanjung_P01_feature_inventory_and_milestones.md): plan: user decisions, Modan2 feature inventory, milestones M0–M7
- [20261223_jikhanjung_P02_database_schema.md](20261223_jikhanjung_P02_database_schema.md): new database schema (implemented, see 004)
- [20261223_jikhanjung_002_core_fast_track_and_prototypes.md](20261223_jikhanjung_002_core_fast_track_and_prototypes.md): landmarks, semi-landmarks, EFA and PCA in core; egui and Tauri prototypes
- [20261223_jikhanjung_003_first_prerelease.md](20261223_jikhanjung_003_first_prerelease.md): v0.0.1-alpha.1, release workflow, self-tests of the packaged prototypes
- [20261224_jikhanjung_004_library_storage.md](20261224_jikhanjung_004_library_storage.md): library storage and the Modan2 importer (P02 implemented)
- [20261224_jikhanjung_005_design.md](20261224_jikhanjung_005_design.md): design reviewed as a whole, `docs/design.md`, both prototypes rebuilt to it
- [20261224_jikhanjung_006_egui_window_on_windows.md](20261224_jikhanjung_006_egui_window_on_windows.md): first run on a real desktop: egui did not open on Windows 11; Direct3D 12 first, failures are shown
- [20261224_jikhanjung_007_real_modan2_libraries.md](20261224_jikhanjung_007_real_modan2_libraries.md): both prototypes open real Modan2 libraries; the importer compared with an original; repository made public
- [20261225_jikhanjung_008_orthographic_and_perspective.md](20261225_jikhanjung_008_orthographic_and_perspective.md): does a specimen deform when turned? alpha.3 and Modan2 measured; switch between orthographic and perspective
- [20261225_jikhanjung_009_editing_variables.md](20261225_jikhanjung_009_editing_variables.md): names, notes, variables and values edited in the table of both prototypes
- [20261226_jikhanjung_010_saving.md](20261226_jikhanjung_010_saving.md): what is changed in either prototype is saved at once into its copy of the library
- [20261225_jikhanjung_P03_sync_server.md](20261225_jikhanjung_P03_sync_server.md): plan: a server with Loco that keeps the libraries of several desktops in step
