//! 3MF: a zip archive with XML files, called parts. A part holds objects, made of triangles or of other objects. One of
//! them, the main part, also says which objects to build.

mod read;
#[cfg(test)]
mod tests;
mod write;

pub use read::read;
pub use write::{FilamentNumbers, Filaments, write_3mf};

/// The part that names the main part.
const RELATIONS: &str = "_rels/.rels";

/// How `RELATIONS` marks the main part.
const MAIN_PART: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
