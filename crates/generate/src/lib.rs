//! Makes a 3D model from a cut-out photo: TRELLIS.2 with DINOv3, computed on the graphics chip of a Mac.
//!
//! ```text
//! photo -> picture -> nudity (goes on or refuses)
//!       -> encoder -> flow (structure) -> structure -> rough voxels
//!       -> flow (shape at 512) -> shape -> surface -> draft
//!       -> flow (shape at 1024) -> shape -> surface -> finished model
//!       -> flow (colours at 1024) -> colours -> the same model in colour
//! ```
//!
//! [`draft`] makes a quick model, [`finish`] the fine one from a draft, [`color`] gives colours to a finished one. This crate knows nothing about projects,
//! printing or the network. The models have no unit: they fit into a cube from -0.5 to 0.5, Z up.
//!
//! The networks and the order of the steps are those of [TRELLIS.2](https://github.com/microsoft/TRELLIS.2) (MIT,
//! Copyright Microsoft Corporation). `assets/licences.txt` names everything that the code here follows.

#[cfg(target_os = "macos")]
mod color;
#[cfg(target_os = "macos")]
mod decoder;
#[cfg(target_os = "macos")]
mod encoder;
pub mod files;
#[cfg(target_os = "macos")]
mod flow;
#[cfg(target_os = "macos")]
mod kernels;
#[cfg(target_os = "macos")]
mod layers;
#[cfg(target_os = "macos")]
mod noise;
#[cfg(target_os = "macos")]
mod nudity;
mod parts;
#[cfg(target_os = "macos")]
mod picture;
#[cfg(target_os = "macos")]
mod sampler;
#[cfg(target_os = "macos")]
mod steps;
#[cfg(not(target_os = "macos"))]
#[path = "without_metal.rs"]
mod steps;
#[cfg(target_os = "macos")]
mod structure;
#[cfg(target_os = "macos")]
mod surface;
#[cfg(all(test, target_os = "macos"))]
mod tests;
#[cfg(target_os = "macos")]
mod voxels;
#[cfg(target_os = "macos")]
mod weights;

pub use parts::{CutOut, Draft, Latent, Origin, Progress};
pub use steps::{color, draft, finish, usable_memory};

/// Goes up whenever the same picture and seed give another model than before.
pub const VERSION: u32 = 2;

/// How much memory the graphics chip needs, in bytes. The most that any subject took was 5.9 GB.
pub const NEEDED_MEMORY: u64 = 7_000_000_000;

/// Why there is no model.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file of the AI model is missing or isn't what it should be.
    #[error("the AI model's file {0}: {1}")]
    File(String, String),
    /// Only the graphics chip of a Mac can compute it.
    #[error("only a Mac can make 3D models from photos")]
    NeedsMac,
    /// The graphics chip or Candle reported an error.
    #[cfg(target_os = "macos")]
    #[error("the graphics chip failed: {0}")]
    Gpu(#[from] candle_core::Error),
    /// Numbers came back that can't be right. macOS may stop long work on the graphics chip without an error.
    #[error("the {0} gave an unusable result")]
    Unusable(&'static str),
    /// The picture has no visible subject.
    #[error("the cut-out is empty")]
    Empty,
    /// Nothing in the picture is transparent, so there is no outline.
    #[error("the photo isn't cut out; the background has to be transparent")]
    NotCutOut,
    /// The picture check says no. It can't be switched off, and it stores and reports nothing.
    #[error("the photo seems to show nudity; Miniaturist makes no 3D models from such photos")]
    Refused,
    /// The networks found nothing, for example because the subject has only a few pixels.
    #[error("the AI model found no shape in the photo; try a larger or clearer one")]
    NoShape,
    /// The stored draft isn't one that [`draft`] made.
    #[error("the draft is damaged; make it again")]
    Draft,
    /// The stored shape of a finished model isn't one that [`finish`] made.
    #[error("what is stored about the model's shape is damaged; make the model again")]
    Shape,
    /// The caller wanted to stop.
    #[error("stopped")]
    Stopped,
}

/// Result with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
