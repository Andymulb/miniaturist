//! Pictures of meshes, drawn by the processor: outlines, depth, shaded views and sheets of them.
//!
//! Places in a picture are given in pixels from its upper left corner, X to the right and Y down. The middle of the
//! first pixel is at (0.5, 0.5).

mod camera;
mod draw;
mod fill;
mod sheet;
mod smooth;
mod spots;
mod view;

pub use camera::Camera;
pub use draw::{Drawing, draw, outline};
pub use sheet::{label, sheet, text};
pub use view::{Paint, view};

/// Picture size in pixels. In pictures with more than 32,768 pixels in one direction, parts are missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureSize {
    /// Pixels from left to right.
    pub width: u32,
    /// Pixels from top to bottom.
    pub height: u32,
}

impl PictureSize {
    /// Number of pixels.
    fn area(self) -> usize {
        self.width as usize * self.height as usize
    }
}
