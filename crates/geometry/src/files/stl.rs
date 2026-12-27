//! STL: a list of triangles, each with its own three corner points, as text or binary.

use std::io::{self, BufWriter, Write};

use glam::Vec3;

use super::{
    Fault,
    numbers::{ENDS_EARLY, u32_at},
    text,
};
use crate::Mesh;

/// Bytes before the first triangle of a binary file: a free text and the number of triangles.
const HEAD: usize = 84;
/// Bytes per triangle of a binary file: normal, three corners and two spare bytes.
const TRIANGLE: usize = 50;

pub fn read(bytes: &[u8]) -> Result<Mesh, Fault> {
    let positions = if is_text(bytes) { read_text(bytes)? } else { read_binary(bytes)? };
    let triangles = (0..positions.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    Ok(Mesh::new(positions, triangles))
}

/// Text files start with "solid". So do some binary ones, but those soon have a zero.
fn is_text(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(HEAD + TRIANGLE)];
    start.trim_ascii_start().to_ascii_lowercase().starts_with(b"solid") && !start.contains(&0)
}

fn read_text(bytes: &[u8]) -> Result<Vec<Vec3>, Fault> {
    let mut positions = Vec::new();
    let mut faces = 0;
    let mut ended = false;
    for line in text::lines(bytes) {
        let mut words = text::words(line);
        let Some(keyword) = words.next() else { continue };
        let is = |word| keyword.eq_ignore_ascii_case(word);
        if is(b"vertex") {
            positions.push(text::triple(&mut words).ok_or_else(|| text::bad_line(line))?.into());
        }
        ended = is(b"endsolid");
        faces += usize::from(is(b"endloop"));
        if (ended || is(b"endloop")) && positions.len() != 3 * faces {
            return Err("one of its faces isn't a triangle".into());
        }
    }
    if !ended {
        return Err("it ends early, without \"endsolid\"".into());
    }
    Ok(positions)
}

fn read_binary(bytes: &[u8]) -> Result<Vec<Vec3>, Fault> {
    let count = u32_at(bytes, HEAD - 4).ok_or("it's too short")? as usize;
    let triangles = bytes[HEAD..].get(..count * TRIANGLE).ok_or(ENDS_EARLY)?;
    let triangles = triangles.as_chunks::<TRIANGLE>().0.iter();
    Ok(triangles.flat_map(|triangle| [12, 24, 36].map(|at| point(&triangle[at..]))).collect())
}

fn point(bytes: &[u8]) -> Vec3 {
    let number = |at| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Vec3::new(number(0), number(4), number(8))
}

/// Writes a binary STL.
pub fn write_stl(mesh: &Mesh, out: impl Write) -> io::Result<()> {
    let mut out = BufWriter::new(out);
    out.write_all(&[0; HEAD - 4])?;
    out.write_all(&u32::try_from(mesh.triangles.len()).map_err(io::Error::other)?.to_le_bytes())?;
    for &triangle in &mesh.triangles {
        let [a, b, c] = mesh.corners(triangle);
        for point in [(b - a).cross(c - a).normalize_or_zero(), a, b, c] {
            for value in point.to_array() {
                out.write_all(&value.to_le_bytes())?;
            }
        }
        out.write_all(&[0; 2])?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "solid corner of a box
        facet normal 0 0 -1
            outer loop
                vertex 0 0 0
                VERTEX 0 2.5e0 0
                vertex 1 0 0
            endloop
        endfacet
        endsolid corner of a box
        ";

    /// A binary file with one triangle and a certain text in front.
    fn binary(text: &str) -> Vec<u8> {
        let mesh = read(TEXT.as_bytes()).unwrap();
        let mut bytes = Vec::new();
        write_stl(&mesh, &mut bytes).unwrap();
        bytes[..80].fill(b' ');
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        bytes
    }

    #[test]
    fn reads_text() {
        let mesh = read(TEXT.as_bytes()).unwrap();
        assert_eq!(mesh, Mesh::new(vec![Vec3::ZERO, Vec3::Y * 2.5, Vec3::X], vec![[0, 1, 2]]));
        for same in [TEXT.replace('\n', "\r\n"), TEXT.to_uppercase()] {
            assert_eq!(read(same.as_bytes()).unwrap(), mesh);
        }
    }

    #[test]
    fn reads_binary_files_that_look_like_text() {
        let mesh = read(TEXT.as_bytes()).unwrap();
        assert_eq!(read(&binary("made with care")).unwrap(), mesh);
        assert_eq!(read(&binary("solid as a rock")).unwrap(), mesh);
    }

    #[test]
    fn refuses_damaged_files() {
        let bytes = binary("");
        assert_eq!(read(&bytes[..bytes.len() - 1]), Err("it ends early".into()));
        assert_eq!(read(&bytes[..70]), Err("it's too short".into()));
        assert_eq!(read(&TEXT.as_bytes()[..180]), Err("it ends early, without \"endsolid\"".into()));
        let typo = TEXT.replace("1 0 0", "1 O 0");
        assert_eq!(read(typo.as_bytes()), Err("one of its lines makes no sense: vertex 1 O 0".into()));
        for more in [0, 2, 4] {
            let face = TEXT.replace("vertex 1 0 0", &"vertex 1 0 0\n".repeat(more));
            assert_eq!(read(face.as_bytes()), Err("one of its faces isn't a triangle".into()));
        }
        let open = TEXT.replace("endloop", "");
        assert_eq!(read(open.as_bytes()), Err("one of its faces isn't a triangle".into()));
    }
}
