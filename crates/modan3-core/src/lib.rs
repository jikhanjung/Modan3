//! Modan3 core: the data model, file formats and morphometric analyses.
//!
//! This crate must not depend on any GUI toolkit, so that everything in it can be
//! tested headless on every platform.

pub mod identity;

/// The application version, taken from the workspace `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
