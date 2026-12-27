//! Stanford PLY: a header that lists the numbers of a point and of a face, then those numbers as text or binary.

use std::io::{self, BufWriter, Write};

use glam::DVec3;

use super::{
    Fault,
    faces::Faces,
    numbers::{Encoding, Kind, Numbers, whole},
    text,
};
use crate::Mesh;

/// A number that every point or face has, or a list of numbers.
struct Property {
    name: String,
    kind: Kind,
    /// For lists: type of the number in front that says how long the list is.
    length: Option<Kind>,
}

/// Things with the same properties, usually "vertex" or "face".
struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

pub fn read(bytes: &[u8]) -> Result<Mesh, Fault> {
    let (elements, mut numbers) = read_header(bytes)?;
    let mut mesh = Mesh::default();
    let mut faces = Faces::default();
    for element in &elements {
        // Every number takes at least a byte. So a wrong count can't ask for much more memory than the file has.
        let count = element.count.min(bytes.len() / element.properties.len().max(1));
        match element.name.as_str() {
            // Faces refer to the first list of points. A second one would have no meaning.
            "vertex" if mesh.positions.is_empty() => {
                mesh.positions.reserve(count);
                read_points(element, &mut numbers, &mut mesh)?;
            }
            "face" => {
                faces.reserve(count);
                element.read(&mut numbers, |_, corners| faces.push(corners))?;
            }
            _ => element.read(&mut numbers, |_, _| {})?,
        }
    }
    mesh.triangles = faces.into_triangles(&mesh.positions)?;
    Ok(mesh)
}

fn read_header(bytes: &[u8]) -> Result<(Vec<Element>, Numbers<'_>), Fault> {
    let mut encoding = None;
    let mut elements: Vec<Element> = Vec::new();
    let mut rest = bytes;
    loop {
        let end = rest.iter().position(|&byte| byte == b'\n').ok_or("its header has no end")?;
        let line = &rest[..end];
        rest = &rest[end + 1..];
        let words = String::from_utf8_lossy(line);
        let words: Vec<&str> = words.split_ascii_whitespace().collect();
        let understood = match words[..] {
            [] | ["ply"] | ["comment" | "obj_info", ..] => Some(()),
            ["format", name, _] => read_encoding(name).map(|found| encoding = Some(found)),
            ["element", name, count] => count.parse().ok().map(|count| {
                elements.push(Element { name: name.into(), count, properties: Vec::new() });
            }),
            ["property", ref kinds @ .., name] => read_property(kinds, name)
                .zip(elements.last_mut())
                .map(|(property, element)| element.properties.push(property)),
            ["end_header"] => {
                let encoding = encoding.ok_or("its header names no format")?;
                return Ok((elements, Numbers { rest, encoding }));
            }
            _ => None,
        };
        understood.ok_or_else(|| text::bad_line(line))?;
    }
}

fn read_encoding(name: &str) -> Option<Encoding> {
    match name {
        "ascii" => Some(Encoding::Text),
        "binary_little_endian" => Some(Encoding::LittleEndian),
        "binary_big_endian" => Some(Encoding::BigEndian),
        _ => None,
    }
}

fn read_property(kinds: &[&str], name: &str) -> Option<Property> {
    let (length, kind) = match *kinds {
        [kind] => (None, kind),
        ["list", length, kind] => (Some(read_kind(length)?), kind),
        _ => return None,
    };
    Some(Property { name: name.into(), kind: read_kind(kind)?, length })
}

fn read_kind(name: &str) -> Option<Kind> {
    match name {
        "char" | "int8" => Some(Kind::I8),
        "uchar" | "uint8" => Some(Kind::U8),
        "short" | "int16" => Some(Kind::I16),
        "ushort" | "uint16" => Some(Kind::U16),
        "int" | "int32" => Some(Kind::I32),
        "uint" | "uint32" => Some(Kind::U32),
        "float" | "float32" => Some(Kind::F32),
        "double" | "float64" => Some(Kind::F64),
        _ => None,
    }
}

fn read_points(element: &Element, numbers: &mut Numbers, mesh: &mut Mesh) -> Result<(), Fault> {
    let find = |name| element.properties.iter().position(|p| p.name == name && p.length.is_none());
    let [Some(x), Some(y), Some(z)] = ["x", "y", "z"].map(find) else {
        return Err("its points have no x, y and z".into());
    };
    let color = match ["red", "green", "blue"].map(find) {
        [Some(red), Some(green), Some(blue)] => {
            Some([red, green, blue].map(|i| (i, 255.0 / element.properties[i].kind.one())))
        }
        _ => None,
    };
    Ok(element.read(numbers, |single, _| {
        mesh.positions.push(DVec3::new(single[x], single[y], single[z]).as_vec3());
        mesh.colors
            .extend(color.map(|channels| channels.map(|(i, scale)| (single[i] * scale).round() as u8)));
    })?)
}

impl Element {
    /// Reads all things of this element and shows each of them: its single numbers (for a list, its length) and its
    /// corners.
    fn read(&self, numbers: &mut Numbers, mut show: impl FnMut(&[f64], &[u32])) -> Result<(), &'static str> {
        if self.properties.is_empty() {
            return Ok(());
        }
        let mut single = vec![0.0; self.properties.len()];
        let mut corners = Vec::new();
        for _ in 0..self.count {
            for (property, single) in self.properties.iter().zip(&mut single) {
                *single = numbers.next(property.length.unwrap_or(property.kind))?;
                if property.length.is_none() {
                    continue;
                }
                let is_corners = matches!(property.name.as_str(), "vertex_indices" | "vertex_index");
                if is_corners {
                    corners.clear();
                }
                for _ in 0..whole(*single)? {
                    let number = numbers.next(property.kind)?;
                    if is_corners {
                        corners.push(whole(number)?);
                    }
                }
            }
            show(&single, &corners);
        }
        Ok(())
    }
}

/// Writes a binary PLY, with colours if the mesh has them.
pub fn write_ply(mesh: &Mesh, out: impl Write) -> io::Result<()> {
    let mut out = BufWriter::new(out);
    writeln!(out, "ply\nformat binary_little_endian 1.0\nelement vertex {}", mesh.positions.len())?;
    writeln!(out, "property float x\nproperty float y\nproperty float z")?;
    if !mesh.colors.is_empty() {
        writeln!(out, "property uchar red\nproperty uchar green\nproperty uchar blue")?;
    }
    writeln!(
        out,
        "element face {}\nproperty list uchar int vertex_indices\nend_header",
        mesh.triangles.len()
    )?;
    for (i, point) in mesh.positions.iter().enumerate() {
        for value in point.to_array() {
            out.write_all(&value.to_le_bytes())?;
        }
        if let Some(color) = mesh.colors.get(i) {
            out.write_all(color)?;
        }
    }
    for triangle in &mesh.triangles {
        out.write_all(&[3])?;
        for index in triangle {
            out.write_all(&index.to_le_bytes())?;
        }
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    /// A file with the numbers of `rows` in the given encoding.
    fn file(encoding: &str, header: &str, rows: &[(Kind, f64)]) -> Vec<u8> {
        let mut bytes = format!("ply\nformat {encoding} 1.0\n{header}\nend_header\n").into_bytes();
        for &(kind, number) in rows {
            let number = match (encoding, kind) {
                ("ascii", _) => format!("{number} ").into_bytes(),
                (_, Kind::U8) => vec![number as u8],
                (_, Kind::U16) => (number as u16).to_be_bytes().into(),
                (_, Kind::I32) => (number as i32).to_be_bytes().into(),
                (_, Kind::F32) => (number as f32).to_be_bytes().into(),
                (_, Kind::F64) => number.to_be_bytes().into(),
                _ => unreachable!(),
            };
            let big = encoding != "binary_little_endian";
            bytes.extend(number.iter().rev().filter(|_| !big).chain(number.iter().filter(|_| big)));
        }
        bytes
    }

    #[test]
    fn reads_every_encoding_and_order() {
        use Kind::*;
        let header = "comment a square, with things the app doesn't need\nobj_info none\n\
            element material 1\nproperty list uchar ushort layers\nproperty int gloss\n\
            element vertex 4\nproperty double z\nproperty ushort blue\nproperty float x\nproperty ushort red\n\
            property float y\nproperty ushort green\nproperty uchar alpha\n\
            element face 1\nproperty uchar flags\nproperty list ushort int vertex_index\n\
            property list uchar float texcoord";
        let mut rows = vec![(U8, 2.0), (U16, 7.0), (U16, 8.0), (I32, -9.0)];
        for [x, y] in [[0.0, 0.0], [1.5, 0.0], [1.5, 1.0], [0.0, 1.0]] {
            rows.extend([
                (F64, -0.1),
                (U16, 0.0),
                (F32, x),
                (U16, 65535.0),
                (F32, y),
                (U16, 25700.0),
                (U8, 9.0),
            ]);
        }
        rows.extend([
            (U8, 1.0),
            (U16, 4.0),
            (I32, 0.0),
            (I32, 1.0),
            (I32, 2.0),
            (I32, 3.0),
            (U8, 1.0),
            (F32, 0.5),
        ]);
        for encoding in ["ascii", "binary_little_endian", "binary_big_endian"] {
            let mesh = read(&file(encoding, header, &rows)).unwrap();
            assert_eq!(mesh.positions[2], Vec3::new(1.5, 1.0, -0.1), "{encoding}");
            assert_eq!(mesh.triangles, [[0, 1, 3], [1, 2, 3]], "{encoding}");
            assert_eq!(mesh.colors, [[255, 100, 0]; 4], "{encoding}");
        }
    }

    const TRIANGLE: &str = "ply\r\nformat ascii 1.0\r\nelement vertex 3\r\nproperty float32 x\r\nproperty float32 y\r\n\
        property float32 z\r\nproperty float red\r\nproperty float green\r\nproperty float blue\r\nelement face 1\r\n\
        property list uint8 int32 vertex_indices\r\nend_header\r\n\
        0 0 0 1 0 0.5\r\n1 0 0 1 0 0.5\r\n0 1 0 1 0 0.5\r\n3 0 1 2\r\n";

    #[test]
    fn reads_colors_from_0_to_1() {
        assert_eq!(read(TRIANGLE.as_bytes()).unwrap().colors, [[255, 0, 128]; 3]);
    }

    #[test]
    fn has_a_color_for_every_point() {
        let second =
            "element vertex 1\r\nproperty char x\r\nproperty char y\r\nproperty char z\r\nelement face 1";
        let twice = TRIANGLE.replace("element face 1", second).replace("3 0 1 2", "9 9 9 3 0 1 2");
        let mesh = read(twice.as_bytes()).unwrap();
        assert_eq!((mesh.positions.len(), mesh.colors.len()), (3, 3));
    }

    #[test]
    fn refuses_damaged_files() {
        let changed = |from, to| read(TRIANGLE.replace(from, to).as_bytes());
        assert_eq!(changed("3 0 1 2\r\n", "3 0 1"), Err("it ends early".into()));
        assert_eq!(changed("vertex 3", "vertex 4000000000000"), Err("it ends early".into()));
        assert_eq!(changed("1 0 0 1", "1 O 0 1"), Err("one of its numbers makes no sense".into()));
        for face in ["3 0 1 -2", "3 0 1 1.5", "3 0 1 nan", "-3 0 1 2", "3.5 0 1 2"] {
            let file = TRIANGLE.replace("int32", "float").replace("uint8", "float");
            let mesh = read(file.replace("3 0 1 2", face).as_bytes());
            assert_eq!(mesh, Err("one of its numbers makes no sense".into()), "{face}");
        }
        assert_eq!(
            changed("ascii", "morse"),
            Err("one of its lines makes no sense: format morse 1.0".into())
        );
        assert_eq!(changed("format ascii 1.0", ""), Err("its header names no format".into()));
        assert_eq!(changed("float32 z", "float32 w"), Err("its points have no x, y and z".into()));
        assert_eq!(changed("end_header", ""), Err("one of its lines makes no sense: 0 0 0 1 0 0.5".into()));
        assert_eq!(read(b"ply\nformat ascii 1.0"), Err("its header has no end".into()));
    }
}
