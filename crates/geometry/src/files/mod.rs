//! Reading and writing 3D files.
//!
//! Every format has a module that turns bytes into a mesh, just as the file has it. [`read`] then checks and tidies it.

mod faces;
mod glb;
mod numbers;
mod obj;
mod ply;
mod stl;
mod text;
mod threemf;
mod zip;

use std::{fmt, mem, path::Path};

use glam::Vec3;

pub use ply::write_ply;
pub use stl::write_stl;
pub use threemf::{FilamentNumbers, Filaments, write_3mf};
pub use zip::write_zip;

use crate::Mesh;

/// Most triangles the app reads, about three times as many as the largest raw models have.
const MOST_TRIANGLES: usize = 20_000_000;

/// What some programs put in front of a text.
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

/// File formats the app reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Stanford PLY, text or binary, with or without vertex colours.
    Ply,
    /// STL, text or binary.
    Stl,
    /// Wavefront OBJ with colours after the point coordinates or none.
    Obj,
    /// glTF 2.0 in one binary file. Textures become colours of the points.
    Glb,
    /// 3D Manufacturing Format.
    #[serde(rename = "3mf")]
    ThreeMf,
}

/// Why a 3D file could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// The file breaks the rules of its format, or uses a part of it that the app doesn't know.
    #[error("can't read this {0} file: {1}")]
    Broken(Format, String),
    /// The file holds more than the app accepts.
    #[error("the model has {found} triangles; the app reads up to {limit}")]
    TooLarge {
        /// Triangles in the file.
        found: usize,
        /// Most triangles the app accepts.
        limit: usize,
    },
    /// The file holds no triangles.
    #[error("the file holds no triangles")]
    Empty,
}

/// What a reader finds wrong with a file; [`read`] adds the format.
#[derive(Debug, PartialEq)]
enum Fault {
    Broken(String),
    TooLarge(usize),
}

impl From<&str> for Fault {
    fn from(reason: &str) -> Self {
        Self::Broken(reason.into())
    }
}

impl From<String> for Fault {
    fn from(reason: String) -> Self {
        Self::Broken(reason)
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Ply => "PLY",
            Self::Stl => "STL",
            Self::Obj => "OBJ",
            Self::Glb => "GLB",
            Self::ThreeMf => "3MF",
        })
    }
}

impl Format {
    /// Recognises the format by the first bytes and, where they don't settle it, by the file name.
    pub fn detect(file_name: &str, bytes: &[u8]) -> Option<Self> {
        match bytes {
            [b'p', b'l', b'y', b'\r' | b'\n', ..] => return Some(Self::Ply),
            [b'g', b'l', b'T', b'F', ..] => return Some(Self::Glb),
            [b'P', b'K', 3, 4, ..] => return Some(Self::ThreeMf),
            [b's', b'o', b'l', b'i', b'd', ..] => return Some(Self::Stl),
            _ => {}
        }
        match Path::new(file_name).extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "ply" => Some(Self::Ply),
            "stl" => Some(Self::Stl),
            "obj" => Some(Self::Obj),
            "glb" => Some(Self::Glb),
            "3mf" => Some(Self::ThreeMf),
            _ => None,
        }
    }
}

/// Reads a mesh. Points at the same place are joined and points without a triangle are left out. Coordinates stay as
/// they are in the file, except that glTF's Y-up axes are turned to Z-up and 3MF units are converted to millimetres.
pub fn read(bytes: &[u8], format: Format) -> Result<Mesh, ReadError> {
    let bytes = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(bytes);
    let raw = match format {
        Format::Ply => ply::read(bytes),
        Format::Stl => stl::read(bytes),
        Format::Obj => obj::read(bytes),
        Format::Glb => glb::read(bytes),
        Format::ThreeMf => threemf::read(bytes),
    };
    let mut mesh = raw.and_then(check).map_err(|fault| match fault {
        Fault::Broken(reason) => ReadError::Broken(format, reason),
        Fault::TooLarge(found) => ReadError::TooLarge { found, limit: MOST_TRIANGLES },
    })?;
    mesh.weld();
    if mesh.is_empty() {
        return Err(ReadError::Empty);
    }
    Ok(without_unused_points(mesh))
}

/// Refuses what would make later steps fail.
fn check(mesh: Mesh) -> Result<Mesh, Fault> {
    if mesh.triangles.len() > MOST_TRIANGLES {
        return Err(Fault::TooLarge(mesh.triangles.len()));
    }
    check_points(&mesh.positions)?;
    check_corners(mesh.triangles.as_flattened(), mesh.positions.len())?;
    Ok(mesh)
}

fn check_points(points: &[Vec3]) -> Result<(), Fault> {
    if points.iter().all(|point| point.is_finite()) {
        Ok(())
    } else {
        Err("a coordinate isn't a finite number".into())
    }
}

/// Refuses corners that refer to points the file doesn't have.
fn check_corners(corners: &[u32], points: usize) -> Result<(), Fault> {
    match corners.iter().max() {
        Some(&highest) if highest as usize >= points => {
            Err(format!("a face refers to point {}, but there are only {points}", u64::from(highest) + 1)
                .into())
        }
        _ => Ok(()),
    }
}

/// Leaves out points without a triangle. A stray one far away would make the model look larger than it is.
fn without_unused_points(mut mesh: Mesh) -> Mesh {
    let used = renumber(&mut mesh.triangles, mesh.positions.len());
    mesh.positions = used.iter().map(|&point| mesh.positions[point as usize]).collect();
    if !mesh.colors.is_empty() {
        mesh.colors = used.iter().map(|&point| mesh.colors[point as usize]).collect();
    }
    mesh
}

/// Numbers the points that the triangles use from 0 on, in the same order, and returns their old numbers. A few
/// triangles take little time, even if there are many points.
fn renumber(triangles: &mut [[u32; 3]], points: usize) -> Vec<u32> {
    let mut numbers = vec![0; points];
    let mut used = Vec::new();
    for &point in triangles.as_flattened() {
        if mem::replace(&mut numbers[point as usize], 1) == 0 {
            used.push(point);
        }
    }
    used.sort_unstable();
    for (number, &point) in used.iter().enumerate() {
        numbers[point as usize] = number as u32;
    }
    for point in triangles.as_flattened_mut() {
        *point = numbers[*point as usize];
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusts_the_content_more_than_the_name() {
        let cases: [(&str, &[u8], Option<Format>); 8] = [
            ("cat.stl", b"ply\nformat", Some(Format::Ply)),
            ("cat.obj", b"glTF\x02", Some(Format::Glb)),
            ("cat", b"PK\x03\x04", Some(Format::ThreeMf)),
            ("cat", b"solid cat", Some(Format::Stl)),
            ("my.cat.STL", b"made with care", Some(Format::Stl)),
            ("cat.obj", b"# cat", Some(Format::Obj)),
            ("cat.jpg", b"\xff\xd8", None),
            ("", b"", None),
        ];
        for (name, bytes, format) in cases {
            assert_eq!(Format::detect(name, bytes), format, "{name}");
        }
    }

    #[test]
    fn joins_points_and_leaves_out_what_has_no_surface() {
        let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 0 0\nv 9 9 9\nf 1 2 3\nf 1 4 2\nf 4 1 3";
        let mesh = read(text.as_bytes(), Format::Obj).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.triangles, [[0, 1, 2], [1, 0, 2]]);
    }

    #[test]
    fn skips_the_mark_in_front_of_a_text() {
        let mesh = read("\u{feff}v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3".as_bytes(), Format::Obj).unwrap();
        assert_eq!(mesh.positions, [Vec3::ZERO, Vec3::X, Vec3::Y]);
    }

    #[test]
    fn refuses_models_that_would_break_later_steps() {
        let error = |text: &str| read(text.as_bytes(), Format::Obj).unwrap_err().to_string();
        let endless = "can't read this OBJ file: a coordinate isn't a finite number";
        assert_eq!(error("v 0 0 nan\nv 1 0 0\nv 0 1 0\nf 1 2 3"), endless);
        assert_eq!(error("v 0 0 1e39\nv 1 0 0\nv 0 1 0\nf 1 2 3"), endless);
        let missing = "can't read this OBJ file: a face refers to point 2, but there are only 1";
        assert_eq!(error("v 0 0 0\nf 1 1 2"), missing);
        assert_eq!(error("v 0 0 0\nf 1 1 1"), "the file holds no triangles");
    }

    #[test]
    fn refuses_too_many_triangles() {
        let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty uchar x\nproperty uchar y\n\
            property uchar z\nelement face 2001\nproperty list ushort uchar vertex_indices\nend_header\n\0\0\0"
            .to_vec();
        let face = [10_000u16.to_le_bytes().as_slice(), &[0; 10_000]].concat();
        bytes.extend(face.repeat(2001));
        let error = read(&bytes, Format::Ply).unwrap_err().to_string();
        assert_eq!(error, "the model has 20005998 triangles; the app reads up to 20000000");
    }
}
