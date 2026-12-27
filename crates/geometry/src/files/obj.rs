//! Wavefront OBJ: a text file with one point or face per line. Materials, normals and curves are ignored.

use super::{Fault, faces::Faces, text};
use crate::Mesh;

/// Colour of points without one in a file where others have it.
const WHITE: [u8; 3] = [255; 3];

pub fn read(bytes: &[u8]) -> Result<Mesh, Fault> {
    let mut mesh = Mesh::default();
    let mut faces = Faces::default();
    let mut corners = Vec::new();
    for line in text::lines(bytes) {
        let mut words = text::words(line);
        match words.next() {
            Some(b"v") => {
                let point = text::triple(&mut words).ok_or_else(|| text::bad_line(line))?;
                if let Some(color) = text::triple(&mut words) {
                    mesh.colors.resize(mesh.positions.len(), WHITE);
                    mesh.colors.push(color.map(|share| (share * 255.0).round() as u8));
                }
                mesh.positions.push(point.into());
            }
            Some(b"f") => {
                corners.clear();
                for word in words {
                    corners.push(corner(word, mesh.positions.len()).ok_or_else(|| text::bad_line(line))?);
                }
                faces.push(&corners);
            }
            _ => {}
        }
    }
    if !mesh.colors.is_empty() {
        mesh.colors.resize(mesh.positions.len(), WHITE);
    }
    mesh.triangles = faces.into_triangles(&mesh.positions)?;
    Ok(mesh)
}

/// The point a corner like `7`, `7/2/5` or `-1` refers to. Negative numbers count back from the last point.
fn corner(word: &[u8], points: usize) -> Option<u32> {
    let number: i64 = text::number(word.split(|&byte| byte == b'/').next()?)?;
    let index = if number < 0 { points as i64 + number } else { number - 1 };
    index.try_into().ok()
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    #[test]
    fn reads_faces_of_all_kinds() {
        let text = "# a roof\nmtllib roof.mtl\nv 0 0 0\nv 2 0 0 \nv 2 1 0\nv 0 1 0\nvt 0.5 0.5\nvn 0 0 1\n\
            usemtl tiles\nf 1/1/1 2//1 3/1 4\r\nv 0 0 5\nf 1 \\\n 2 \\\r\n -1\nl 1 2\n";
        let mesh = read(text.as_bytes()).unwrap();
        assert_eq!(mesh.positions, [(0, 0, 0), (2, 0, 0), (2, 1, 0), (0, 1, 0), (0, 0, 5)].map(point));
        assert_eq!(mesh.triangles, [[0, 1, 4], [0, 1, 3], [1, 2, 3]]);
        assert!(mesh.colors.is_empty());
    }

    #[test]
    fn points_without_a_color_are_white() {
        let text = "v 0 0 0\nv 1 0 0 1 0.5 0\nv 0 1 0\nf 1 2 3";
        assert_eq!(read(text.as_bytes()).unwrap().colors, [WHITE, [255, 128, 0], WHITE]);
    }

    #[test]
    fn refuses_lines_that_make_no_sense() {
        for line in ["v 1 2", "v 1 2 z", "f 1 2 x", "f 1 2 0", "f 1 2 -2"] {
            let text = format!("v 0 0 0\n{line}\nf 1 1 1");
            assert_eq!(read(text.as_bytes()), Err(format!("one of its lines makes no sense: {line}").into()));
        }
    }

    fn point((x, y, z): (i16, i16, i16)) -> Vec3 {
        Vec3::new(x.into(), y.into(), z.into())
    }
}
