//! Stands in for `apple.rs` on other systems.

use image::{GrayImage, RgbImage};

use crate::{PhotoError, read::Decoded};

/// There is no other decoder to ask.
pub fn decode(_bytes: &[u8]) -> Result<Decoded, PhotoError> {
    Err(PhotoError::Unreadable("use JPEG, PNG, WebP or TIFF".to_owned()))
}

/// Without the system, colour profiles are ignored.
pub fn convert_to_srgb(_picture: &mut RgbImage, _profile: &[u8]) {}

/// The automatic cut-out needs a Mac.
pub fn number_subjects(_picture: &RgbImage) -> Result<GrayImage, PhotoError> {
    Err(PhotoError::NeedsMac)
}
