//! Which colour each bit of a figure gets in the print, and what that costs.
//!
//! [`Colours`] holds what a person decides. For filament, [`Colours::filaments`] turns it into a list, and [`Print::new`]
//! gives one of them to each triangle of the finished figure. [`carry`] brings the colours of the raw model to a [`Fine`]
//! surface. [`Markings`] finds the areas in them, and [`Print::split`] gives each one a filament and cuts the triangles along
//! the borders. For a print service that prints all colours, [`Full`] adds base and name. The shape never changes.
//! [`share_seen`] measures how much of a figure a photo shows, because all other colours from it are a
//! guess. [`Tone`] brings the colours of the raw model nearer to those of the photo.

mod areas;
mod carry;
mod choice;
mod choose;
mod cloud;
mod colour;
mod cut;
mod difference;
mod even;
mod fine;
mod full;
mod layers;
mod markings;
mod net;
mod print;
mod seen;
mod service;
mod shades;
#[cfg(test)]
mod shapes;
mod tone;

pub use carry::{carry, onto};
pub use choice::{Colours, Filaments, MOST_FILAMENTS, Place, Source};
pub use cloud::Cloud;
pub use colour::{Called, Colour, ColourName, UnknownColour, called};
pub use fine::{Fine, apart};
pub use full::{Full, brighter};
pub use markings::{Marked, Markings};
pub use print::{Cost, Print, Spotted, Spread};
pub use seen::share_seen;
pub use service::{MOST_TRIANGLES, for_service};
pub use tone::Tone;
