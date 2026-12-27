//! From a raw 3D model to a figure that can be printed.
//!
//! A [`Recipe`] holds everything a person decides about a figure. [`Maker`] turns a raw model and a recipe into a
//! [`Figure`]: it sets the model upright, closes it to one solid body, applies the repairs, puts it on its base and
//! checks the result against the limits of the print method. Same model and same recipe always give the same figure.

mod base;
mod body;
mod cells;
mod check;
mod feet;
mod join;
mod lettering;
mod make;
mod place;
mod polish;
mod recipe;
mod remove;
mod repair;
mod section;
#[cfg(test)]
mod shapes;
mod stand;
mod strands;
mod strengthen;
mod surface;
mod thicken;
mod values;

pub use base::NameFit;
pub use check::{Cure, Finding, FindingKind, Part, PrintReport, Severity, WIDEST_OPENING};
pub use join::Piece;
pub use lettering::{Font, LARGEST_LETTERS};
pub use make::{Figure, FigureError, Maker, Note, Step, Trial};
pub use place::{loose_share, stance};
pub use recipe::{Base, BaseShape, Limits, Method, Placement, Recipe, Repair, Spot, Up};
pub use stand::{BasePlan, FittedLeg, FootState, NamePlan, Stand, Standing, StandingFoot};
pub use values::{THICKEST, WIDEST};
