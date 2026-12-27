//! Reading photos and cutting out their subject.

#[cfg(target_os = "macos")]
mod apple;
#[cfg(not(target_os = "macos"))]
#[path = "without_apple.rs"]
mod apple;
mod read;
mod subject;

use image::{GrayImage, RgbImage};

pub use read::{is_picture, read};
pub use subject::find_subjects;

/// A photo, turned upright.
#[derive(Clone, Debug)]
pub struct Photo {
    /// The picture.
    pub pixels: RgbImage,
    /// Focal length as if taken with a 35 mm film camera, in mm, if the file tells it.
    pub focal_35mm: Option<f32>,
    /// Shape of the subject if the file is a cut-out with transparency.
    pub mask: Option<GrayImage>,
}

/// Something in a photo that can become a figure.
#[derive(Clone, Debug)]
pub struct Subject {
    /// As large as the photo: 255 on the subject, 0 elsewhere, values between at soft edges.
    pub mask: GrayImage,
    /// Box around it in pixels: left, top, width, height.
    pub bounds: [u32; 4],
}

/// Why a photo can't be used.
#[derive(Debug, thiserror::Error)]
pub enum PhotoError {
    /// Not a picture, or in a format the app doesn't know.
    #[error("the app can't read this picture: {0}")]
    Unreadable(String),
    /// Too many pixels.
    #[error("the picture has {found} megapixels; the app reads up to {limit}")]
    TooLarge {
        /// Megapixels in the file.
        found: u32,
        /// Most megapixels the app accepts.
        limit: u32,
    },
    /// The automatic cut-out found nothing.
    #[error(
        "no subject found in the photo: crop it closer, or cut the subject out yourself and use a PNG with transparency"
    )]
    NoSubject,
    /// The automatic cut-out needs a Mac.
    #[error("the automatic cut-out needs a Mac: use a PNG with transparency instead")]
    NeedsMac,
    /// The automatic cut-out doesn't work on this Mac.
    #[error("the automatic cut-out failed ({0}): use a PNG with transparency instead")]
    CutOutFailed(String),
}
