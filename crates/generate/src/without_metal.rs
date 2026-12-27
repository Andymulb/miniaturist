//! Without the graphics chip of a Mac there is no 3D model.

use miniaturist_geometry::Mesh;

use crate::{CutOut, Draft, Error, Latent, Origin, Progress, Result, files::Files};

/// Makes nothing.
pub fn draft(
    _files: &Files,
    _picture: &CutOut,
    _seed: u32,
    _go_on: &dyn Fn(Progress) -> bool,
) -> Result<(Draft, Mesh)> {
    Err(Error::NeedsMac)
}

/// Makes nothing.
pub fn finish(
    _files: &Files,
    _picture: &CutOut,
    _draft: &Draft,
    _go_on: &dyn Fn(Progress) -> bool,
) -> Result<(Latent, Mesh)> {
    Err(Error::NeedsMac)
}

/// Makes nothing.
pub fn color(
    _files: &Files,
    _picture: &CutOut,
    _origin: &Origin,
    _attempt: u8,
    _go_on: &dyn Fn(Progress) -> bool,
) -> Result<Mesh> {
    Err(Error::NeedsMac)
}

/// None.
pub fn usable_memory() -> u64 {
    0
}
