//! glTF 2.0 in one binary file (GLB): a JSON text that describes a tree of meshes, and the numbers it refers to.

mod color;
mod json;
mod rows;
mod skeleton;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use glam::{Affine3A, DVec3, Mat3A, Vec3A};

use self::json::{Gltf, Primitive};
use super::{
    Fault, MOST_TRIANGLES, check_corners,
    numbers::{ENDS_EARLY, u32_at, whole},
    renumber,
};
use crate::Mesh;

/// Turns glTF's axes, with Y up and the front towards +Z, to Z up and the front towards -Y.
const Z_UP: Affine3A =
    Affine3A { matrix3: Mat3A::from_cols(Vec3A::X, Vec3A::Z, Vec3A::NEG_Y), translation: Vec3A::ZERO };

/// Extensions a file may insist on. Two need no code: numbers of every type are read, and light doesn't matter.
const KNOWN_EXTENSIONS: [&str; 4] =
    ["KHR_mesh_quantization", "KHR_materials_unlit", "KHR_texture_transform", "EXT_texture_webp"];

/// Most primitives, with every use of a mesh counted.
const MOST_PARTS: usize = 100_000;

/// Most bytes of the JSON text. In memory, a text made for that takes 130 times as much.
const LONGEST_JSON: usize = 10_000_000;

const MISSING: &str = "it refers to something that isn't there";

struct File<'a> {
    json: Gltf,
    data: &'a [u8],
}

/// One use of a primitive.
struct Part<'a> {
    primitive: &'a Primitive,
    /// Place of the node that uses it.
    place: Affine3A,
    skin: Option<usize>,
}

/// The place of each node in the scene.
type Places = HashMap<usize, Affine3A>;

pub fn read(bytes: &[u8]) -> Result<Mesh, Fault> {
    let file = File::open(bytes)?;
    let (mut parts, places) = file.parts()?;
    // Any number of nodes can share a mesh, so count before copying.
    let found = parts.iter().map(|part| file.triangle_count(part.primitive)).sum::<Result<usize, Fault>>()?;
    if found > MOST_TRIANGLES {
        return Err(Fault::TooLarge(found));
    }
    let skins = file.json.skins.iter().map(|skin| file.bones(skin, &places));
    let skins = skins.collect::<Result<Vec<_>, Fault>>()?;
    let colored = parts.iter().any(|part| file.has_color(part.primitive));
    // Only the latest picture is kept, so parts with the same one follow each other.
    parts.sort_by_key(|part| file.picture_of(part.primitive));
    let mut picture = None;
    let mut all = Mesh::default();
    for part in &parts {
        let (mut mesh, points) = file.mesh(part, &skins)?;
        if mesh.is_empty() {
            continue;
        }
        if colored {
            mesh.colors = file.colors(part.primitive, &points, &mut picture)?;
        }
        all.append(&mesh);
    }
    Ok(all)
}

impl<'a> File<'a> {
    fn open(bytes: &'a [u8]) -> Result<Self, Fault> {
        let (Some(version), Some(length)) = (u32_at(bytes, 4), u32_at(bytes, 8)) else {
            return Err("it's too short".into());
        };
        if !bytes.starts_with(b"glTF") {
            return Err("it doesn't start with \"glTF\"".into());
        }
        if version != 2 {
            return Err(format!("it's glTF version {version}; the app reads version 2").into());
        }
        if length as usize > bytes.len() {
            return Err(ENDS_EARLY.into());
        }
        let mut rest = &bytes[12..];
        let json = next_chunk(&mut rest, b"JSON")?.ok_or("it has no description")?;
        if json.len() > LONGEST_JSON {
            return Err("its description is far longer than a model needs".into());
        }
        let data = next_chunk(&mut rest, b"BIN\0")?.unwrap_or_default();
        let json: Gltf =
            serde_json::from_slice(json).map_err(|error| format!("its description is damaged: {error}"))?;
        let mut extensions = json.extensions_required.iter();
        match extensions.find(|name| !KNOWN_EXTENSIONS.contains(&name.as_str())) {
            None => Ok(Self { json, data }),
            Some(name) if name.ends_with("_compression") => {
                Err(format!("its shape is compressed ({name}); export it again without compression").into())
            }
            Some(name) => Err(unknown_extension(name)),
        }
    }

    /// All primitives of the scene, and the places of its nodes.
    fn parts(&self) -> Result<(Vec<Part<'_>>, Places), Fault> {
        let scene = self.json.scenes.get(self.json.scene).ok_or("it has no scene")?;
        let mut nodes: Vec<_> = scene.nodes.iter().map(|&node| (node, Z_UP)).collect();
        let mut parts = Vec::new();
        let mut places = Places::new();
        // The list grows on the way, because nodes can hold other nodes.
        let mut next = 0;
        while let Some(&(number, above)) = nodes.get(next) {
            let node = self.json.nodes.get(number).ok_or(MISSING)?;
            let place = above * node.place();
            places.insert(number, place);
            if let Some(mesh) = node.mesh {
                let mesh = self.json.meshes.get(mesh).ok_or(MISSING)?;
                // Files can use this extension without insisting on it. The copies it makes would be missing.
                if node.extensions.copies.is_some() {
                    return Err(unknown_extension("EXT_mesh_gpu_instancing"));
                }
                if node.weights.as_ref().unwrap_or(&mesh.weights).iter().any(|&weight| weight != 0.0) {
                    return Err(
                        "it mixes several shapes (morph targets or shape keys), which the app doesn't do; \
                        apply them and export it again"
                            .into(),
                    );
                }
                let uses = mesh.primitives.iter().map(|primitive| Part { primitive, place, skin: node.skin });
                parts.extend(uses);
            }
            nodes.extend(node.children.iter().map(|&child| (child, place)));
            if nodes.len() > self.json.nodes.len() {
                return Err("some of its nodes contain themselves".into());
            }
            if parts.len() > MOST_PARTS {
                return Err(format!("it has more than {MOST_PARTS} parts").into());
            }
            next += 1;
        }
        Ok((parts, places))
    }

    fn triangle_count(&self, part: &Primitive) -> Result<usize, Fault> {
        let corners = match (part.points(), part.indices) {
            (None, _) => 0,
            (Some(points), None) => self.rows(points, 3)?.count,
            (Some(_), Some(indices)) => self.rows(indices, 1)?.count,
        };
        Ok(match part.mode() {
            4 => corners / 3,
            5 | 6 => corners.saturating_sub(2),
            _ => 0,
        })
    }

    /// A part in its place, and the numbers of its points in the file.
    fn mesh(&self, part: &Part, skins: &[Option<Vec<Affine3A>>]) -> Result<(Mesh, Vec<u32>), Fault> {
        let Some(positions) = part.primitive.points() else { return Ok(Default::default()) };
        let positions = self.rows(positions, 3)?;
        let mut triangles = self.triangles(part.primitive)?;
        check_corners(triangles.as_flattened(), positions.count)?;
        let points = renumber(&mut triangles, positions.count);
        let positions = positions.pick(&points)?.map(|position| DVec3::from(position).as_vec3());
        let positions = match part.skin {
            None => positions.map(|position| part.place.transform_point3(position)).collect(),
            Some(skin) => {
                let bones = skins.get(skin).and_then(Option::as_ref).ok_or(MISSING)?;
                self.posed(part.primitive, &points, positions, bones)?
            }
        };
        // Even if bones move the points, the node says which side of a triangle is its front.
        if part.place.matrix3.determinant() < 0.0 {
            triangles.iter_mut().for_each(|triangle| triangle.swap(1, 2));
        }
        Ok((Mesh::new(positions, triangles), points))
    }

    fn triangles(&self, part: &Primitive) -> Result<Vec<[u32; 3]>, Fault> {
        let indices = part.indices.map(|indices| self.rows(indices, 1)).transpose()?;
        let point = |corner| match &indices {
            // There is never a point with the highest number.
            Some(indices) => whole(indices.get::<1>(corner)[0]).unwrap_or(u32::MAX),
            None => corner as u32,
        };
        Ok((0..self.triangle_count(part)?).map(|i| corners(part.mode(), i).map(point)).collect())
    }
}

fn unknown_extension(name: &str) -> Fault {
    format!("it needs {name}, an extension of glTF that the app doesn't know").into()
}

/// Which corners belong to a triangle.
fn corners(mode: u32, triangle: usize) -> [usize; 3] {
    let i = triangle;
    match mode {
        5 => [i, i + 1 + i % 2, i + 2 - i % 2],
        6 => [0, i + 1, i + 2],
        _ => [3 * i, 3 * i + 1, 3 * i + 2],
    }
}

/// The content of the next chunk, if it has the wanted type.
fn next_chunk<'a>(rest: &mut &'a [u8], wanted: &[u8; 4]) -> Result<Option<&'a [u8]>, Fault> {
    let Some((&[a, b, c, d, ref kind @ ..], after)) = rest.split_first_chunk::<8>() else { return Ok(None) };
    let length = u32::from_le_bytes([a, b, c, d]) as usize;
    let (content, after) = after.split_at_checked(length).ok_or(ENDS_EARLY)?;
    *rest = after;
    Ok((kind == wanted).then_some(content))
}
