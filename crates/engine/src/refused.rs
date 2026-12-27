//! Why an operation didn't do what was asked.

use miniaturist_figure::{FigureError, Font};
use schemars::JsonSchema;
use serde::Serialize;

/// Why an operation didn't do what was asked. Every sentence can become one; then programs only learn that it was refused.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Refused {
    /// A sentence for the caller. It says why, and what to do.
    pub text: String,
    pub reason: Refusal,
}

/// What a program can know about a refusal: only what a page has to act on, and what people meet often.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "refusal", rename_all = "snake_case")]
pub(crate) enum Refusal {
    /// The project has changed since somebody saw what this was about.
    Changed,
    /// The figure as it is now has no problem with this id.
    ProblemGone,
    /// The repair found nothing to work on.
    NoEffect,
    /// The name on the base can't be written so large that it can be printed.
    NoRoomForName,
    /// Somebody has put the base where no foot stands on it.
    OffBase,
    /// No figure comes out of the model with these settings.
    NoFigure,
    /// A number lies outside of its range, which includes both ends.
    OutOfRange {
        /// What the operation calls it, for example "height_mm".
        name: &'static str,
        from: f32,
        to: f32,
    },
    /// A typeface lacks a letter of the name on the base.
    LetterMissing {
        /// The letter with its accents.
        letter: String,
        /// A typeface that has all letters of the name.
        other_font: Option<Font>,
    },
    /// The figure would be too long to print, for example a snake.
    TooLong {
        /// Its length at this height.
        length_mm: f32,
        /// The largest height that works.
        highest_mm: f32,
    },
    /// The file is neither a photo nor a 3D model that the app can read.
    Unreadable {
        /// Its path as the operation was given it, or its name if it is still on its way from the browser.
        file: String,
    },
    /// No subject was found in the photo.
    NoSubject,
    /// The picture check says no. There is no switch for it, and it stores and reports nothing.
    PhotoRefused,
    /// The AI model found no shape in the photo.
    NoShape,
    /// Colours from the photo didn't work out. The figure is there without them.
    NoColours,
    /// The disk has no room for the AI model.
    NoSpace { needed_bytes: u64, free_bytes: u64 },
    /// The AI model didn't arrive whole. The next try goes on where this one stopped.
    NotLoaded,
    /// This computer can't make 3D models from photos: it isn't a Mac, or it has too little memory.
    NotThisComputer,
    /// Somebody stopped the work, or it isn't needed any more.
    Stopped,
    /// There is no such project, or not any more.
    NoProject,
    /// The disk is full, or the folder can't be written to.
    CantSave,
    /// Only the sentence says more.
    Other,
}

impl Refusal {
    /// The refusal with its sentence.
    pub fn because(self, text: impl Into<String>) -> Refused {
        Refused { text: text.into(), reason: self }
    }
}

impl Refused {
    /// Says more, for the same reason.
    pub fn retold(self, tell: impl FnOnce(String) -> String) -> Self {
        Self { text: tell(self.text), reason: self.reason }
    }
}

impl From<String> for Refused {
    fn from(text: String) -> Self {
        Refusal::Other.because(text)
    }
}

impl From<&str> for Refused {
    fn from(text: &str) -> Self {
        Refusal::Other.because(text)
    }
}

impl From<FigureError> for Refused {
    fn from(error: FigureError) -> Self {
        let text = error.to_string();
        let reason = match error {
            FigureError::OutOfRange { name, from, to, .. } => Refusal::OutOfRange { name, from, to },
            FigureError::NoRoomForName => Refusal::NoRoomForName,
            FigureError::OffBase => Refusal::OffBase,
            FigureError::LetterMissing { letter, other } => {
                Refusal::LetterMissing { letter, other_font: other }
            }
            FigureError::TooLong { length_mm, highest_mm, .. } => Refusal::TooLong { length_mm, highest_mm },
            FigureError::Model(_) => Refusal::NoFigure,
            FigureError::Recipe(_) | FigureError::Stopped => Refusal::Other,
        };
        reason.because(text)
    }
}
