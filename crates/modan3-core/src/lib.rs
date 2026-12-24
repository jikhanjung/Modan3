//! Modan3 core: the data model, file formats and morphometric analyses.
//!
//! This crate must not depend on any GUI toolkit, so that everything in it can be
//! tested headless on every platform.

pub mod curve;
pub mod efa;
pub mod error;
pub mod identity;
pub mod library;
pub mod mesh;
pub mod pca;
pub mod plot;
pub mod procrustes;
pub mod shape;
#[cfg(test)]
mod testing;
mod text;
pub mod tps;
pub mod warp;

pub use error::{Error, Result};

/// The application version, taken from the workspace `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
