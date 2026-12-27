//! Meshes, 3D files, voxel grids, solid bodies and pictures.
//!
//! This crate knows nothing about figures or photos. Lengths are millimetres unless a function says otherwise,
//! Z points up, and triangles run counter-clockwise when seen from outside.

pub mod files;
mod grid;
mod mesh;
pub mod picture;
pub mod solid;
pub mod srgb;
pub mod voxel;

pub use glam;
pub use grid::Grid;
pub use mesh::{Bounds, Mesh, Surface, connected};
