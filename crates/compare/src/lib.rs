//! Measures how well a figure matches photos of its subject.
//!
//! A photo shows an outline. The outline tells where the camera stood and where the figure differs from the subject,
//! but only across the line of sight: how thick the figure is towards the camera stays open until another photo shows
//! it from the side. Differences are reported only when they are clearly larger than the error of the measurement.
//!
//! How it works:
//!
//! 1. `look` brings the subject of the photo to a fixed size, wipes specks away and draws the line around it.
//! 2. `search` looks at the figure from all sides and lays each outline over the photo's outline.
//! 3. `fit` moves the camera of the best ones until the outlines agree. What doesn't agree stops pulling, so that a
//!    short ear doesn't turn the camera. `locate` leads from many rough cameras to a few exact ones, and leaves out a
//!    whole handle or tail if the rest fits clearly better without it.
//! 4. `measure` finds the places where the outlines still differ, and `judge` decides which of them are large enough to
//!    be told, and whether the camera is certain enough to say anything. What only some of the looks at the photo have
//!    shown is told as a guess.

mod equations;
mod figure;
mod fit;
mod judge;
mod locate;
mod look;
mod measure;
mod outline;
mod pose;
mod regions;
mod search;

#[cfg(test)]
mod tests;

use glam::{Vec2, Vec3};
use image::GrayImage;
use miniaturist_geometry::{Mesh, picture::Camera};
use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{figure::Figure, fit::Hints, locate::Figures, look::Look};

/// A photo to compare with.
#[derive(Clone, Copy, Debug)]
pub struct PhotoOutline<'a> {
    /// As large as the photo: 255 on the subject, 0 elsewhere.
    pub mask: &'a GrayImage,
    /// Focal length as if taken with a 35 mm film camera, in mm, if known.
    pub focal_35mm: Option<f32>,
}

/// Answer to the question "Does it match the photo?".
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comparison {
    /// One entry per photo, in the same order.
    pub photos: Vec<PhotoResult>,
    /// True if photos from clearly different sides agree with the figure, so that its thickness is checked too.
    pub depth_checked: bool,
}

/// What one photo says about the figure.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhotoResult {
    /// The answer in one word.
    pub verdict: Verdict,
    /// Where the photo was taken from, relative to the figure.
    pub camera: Camera,
    /// Places where the figure differs from the photo, those that are sure first.
    pub differences: Vec<Difference>,
    /// If the figure matches, its outline is within this many mm of the photo's, except for the places above. If it
    /// differs, differences up to this many mm can't be told from the error of the measurement.
    pub error: f32,
}

/// The answer in one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// No difference seen from the camera's side that is sure.
    Matches,
    /// The figure differs for sure.
    Differs,
    /// Unclear: the outline fits from nowhere, or only roughly. The photo shows too little of the subject, the cut-out is
    /// wrong, or the figure has other proportions.
    NoFit,
    /// Unclear: the outline fits about equally well from several places, and each leads to another answer.
    SeveralPlaces,
}

impl Verdict {
    /// Whether the photo says anything about the figure.
    pub fn is_clear(self) -> bool {
        matches!(self, Self::Matches | Self::Differs)
    }
}

/// A place where the figure differs from the photo.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Difference {
    /// Which of the two has more.
    pub kind: Kind,
    /// Largest distance between the two outlines there, in mm on the figure.
    pub size: f32,
    /// Middle of the place in the photo, in pixels from the upper left corner.
    pub in_photo: Vec2,
    /// The nearest place on the figure, in mm.
    pub on_figure: Vec3,
    /// False if only some of the looks at the photo have shown this place, so that the cut-out may be wrong there.
    pub is_sure: bool,
}

/// Which of the two has more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "DifferenceKind")]
pub enum Kind {
    /// The photo shows something that the figure lacks.
    Missing,
    /// The figure has something that the photo doesn't show.
    Extra,
}

/// Why nothing could be compared.
#[derive(Debug, thiserror::Error)]
pub enum CompareError {
    /// The mask of the photo with this index is empty or full.
    #[error("the cut-out of the photo with the index {0} shows no subject")]
    NoSubject(usize),
    /// The figure has no surface.
    #[error("the figure is empty")]
    NoFigure,
    /// The work was stopped from outside.
    #[error("stopped")]
    Stopped,
}

/// Compares a figure (in mm, standing upright, without its base) with photos of its subject. `stopped` is asked now
/// and then; returning true ends the work.
pub fn compare(
    figure: &Mesh,
    photos: &[PhotoOutline<'_>],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Comparison, CompareError> {
    let figures = Figures::new(Figure::new(figure).ok_or(CompareError::NoFigure)?);
    let photos: Vec<_> = photos
        .par_iter()
        .enumerate()
        .map(|(i, photo)| {
            let look = Look::new(photo.mask).ok_or(CompareError::NoSubject(i))?;
            let hints = Hints::new(photo, &look);
            let fits = locate::locate(&figures, &look, &hints, stopped);
            if stopped() {
                return Err(CompareError::Stopped);
            }
            judge::judge(&figures.whole, &look, &fits).ok_or(CompareError::NoSubject(i))
        })
        .collect();
    let photos = photos.into_iter().collect::<Result<Vec<_>, _>>()?;
    let depth_checked = judge::shows_depth(&photos);
    Ok(Comparison { photos: photos.into_iter().map(|photo| photo.result).collect(), depth_checked })
}
