# Changelog

All notable changes to Modan3 are recorded here. This file is the single source of
release notes (desktop/packaging-release.md §7). Versions follow SemVer with the pre-1.0
convention: breaking changes bump MINOR.

## [Unreleased]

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
