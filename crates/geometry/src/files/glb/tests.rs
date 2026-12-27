use std::io::Cursor;

use glam::Vec3;
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};

use super::*;

/// Numbers that glTF has given to the types of numbers.
const U8: u32 = 5121;
const I16: u32 = 5122;
const U16: u32 = 5123;
const U32: u32 = 5125;
const F32: u32 = 5126;

/// The two parts of a file, ready to be changed.
struct Draft {
    json: Value,
    data: Vec<u8>,
}

impl Draft {
    /// A square of two triangles, two points per edge, with a front that faces +Z.
    fn square() -> Self {
        let json = json!({
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "mode": 5 }] }],
            "accessors": [],
            "bufferViews": [],
        });
        let mut draft = Self { json, data: Vec::new() };
        draft.add(F32, "VEC3", &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0]);
        draft
    }

    /// Adds rows of numbers and returns the number of their accessor.
    fn add(&mut self, kind: u32, shape: &str, numbers: &[f64]) -> usize {
        let start = self.data.len();
        for &number in numbers {
            match kind {
                U8 => self.data.push(number as u8),
                I16 => self.data.extend((number as i16).to_le_bytes()),
                U16 => self.data.extend((number as u16).to_le_bytes()),
                U32 => self.data.extend((number as u32).to_le_bytes()),
                _ => self.data.extend((number as f32).to_le_bytes()),
            }
        }
        let count = numbers.len() / shape.trim_start_matches("VEC").parse().unwrap_or(1);
        let view = self.view(start);
        let accessors = self.json["accessors"].as_array_mut().unwrap();
        accessors.push(json!({ "bufferView": view, "componentType": kind, "count": count, "type": shape }));
        accessors.len() - 1
    }

    /// Makes a buffer view of everything from `start` on.
    fn view(&mut self, start: usize) -> usize {
        let views = self.json["bufferViews"].as_array_mut().unwrap();
        views.push(json!({ "buffer": 0, "byteOffset": start, "byteLength": self.data.len() - start }));
        views.len() - 1
    }

    fn primitive(&mut self) -> &mut Value {
        &mut self.json["meshes"][0]["primitives"][0]
    }

    fn bytes(&self) -> Vec<u8> {
        let json = self.json.to_string();
        let number = |number: usize| (number as u32).to_le_bytes();
        let mut bytes = [b"glTF".as_slice(), &number(2), &number(28 + json.len() + self.data.len())].concat();
        bytes.extend([&number(json.len()), b"JSON", json.as_bytes()].concat());
        bytes.extend([&number(self.data.len()), b"BIN\0", self.data.as_slice()].concat());
        bytes
    }

    fn read(&self) -> Result<Mesh, Fault> {
        read(&self.bytes())
    }
}

#[test]
fn turns_y_up_to_z_up() {
    let mesh = Draft::square().read().unwrap();
    assert_eq!(mesh.positions, [Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::X + Vec3::Z]);
    assert_eq!(mesh.triangles, [[0, 1, 2], [1, 3, 2]]);
}

#[test]
fn puts_every_node_in_its_place() {
    let mut draft = Draft::square();
    draft.json["nodes"] = json!([
        { "children": [1, 2], "translation": [10, 0, 0], "scale": [2, 2, 2] },
        { "mesh": 0, "rotation": [0, 1, 0, 0] },
        { "mesh": 0, "matrix": [-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 5, 1] },
        { "mesh": 0 },
    ]);
    let mesh = draft.read().unwrap();
    let far =
        [[10, 0, 0], [8, 0, 0], [10, 0, 2], [8, 0, 2], [10, -10, 0], [8, -10, 0], [10, -10, 2], [8, -10, 2]];
    let near = far.map(|corner| Vec3::from(corner.map(|number: i16| number.into())));
    assert_eq!(mesh.positions.len(), near.len());
    assert!(mesh.positions.iter().zip(near).all(|(a, b)| a.distance(b) < 1e-5), "{:?}", mesh.positions);
    // The second square is mirrored. Its front still has to be the front.
    assert_eq!(mesh.triangles, [[0, 1, 2], [1, 3, 2], [4, 6, 5], [5, 6, 7]]);
}

#[test]
fn reads_triangles_strips_and_fans() {
    let cases = [
        (4, U8, [0.0, 1.0, 2.0, 2.0, 1.0, 3.0].as_slice(), [[0, 1, 2], [2, 1, 3]]),
        (4, U16, &[0.0, 1.0, 2.0, 2.0, 1.0, 3.0], [[0, 1, 2], [2, 1, 3]]),
        (5, U32, &[0.0, 1.0, 2.0, 3.0], [[0, 1, 2], [1, 3, 2]]),
        (6, U32, &[0.0, 1.0, 3.0, 2.0], [[0, 1, 3], [0, 3, 2]]),
    ];
    for (mode, kind, corners, expected) in cases {
        let mut draft = Draft::square();
        let indices = draft.add(kind, "SCALAR", corners);
        draft.primitive()["indices"] = json!(indices);
        draft.primitive()["mode"] = json!(mode);
        assert_eq!(draft.read().unwrap().triangles, expected, "mode {mode}");
    }
    let mut lines = Draft::square();
    lines.primitive()["mode"] = json!(1);
    assert!(lines.read().unwrap().is_empty());
}

#[test]
fn reads_packed_numbers_with_gaps() {
    let mut draft = Draft::square();
    let points = draft.add(
        I16,
        "VEC4",
        &[
            0.0, 0.0, 0.0, 9.0, 32767.0, 0.0, 0.0, 9.0, 0.0, 32767.0, 0.0, 9.0, 32767.0, 32767.0, -32768.0,
            9.0,
        ],
    );
    draft.json["accessors"][points]["type"] = json!("VEC3");
    draft.json["accessors"][points]["normalized"] = json!(true);
    draft.json["bufferViews"][points]["byteStride"] = json!(8);
    draft.json["extensionsRequired"] = json!(["KHR_mesh_quantization"]);
    draft.primitive()["attributes"]["POSITION"] = json!(points);
    let mesh = draft.read().unwrap();
    assert_eq!(mesh.positions, [Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::new(1.0, 1.0, 1.0)]);
}

#[test]
fn mixes_the_colors_of_material_points_and_picture() {
    let mut draft = Draft::square();
    assert!(draft.read().unwrap().colors.is_empty());

    // A quarter of the light of white looks more than half as bright.
    draft.json["materials"] = json!([{ "pbrMetallicRoughness": { "baseColorFactor": [1, 0.25, 1, 1] } }]);
    draft.primitive()["material"] = json!(0);
    assert_eq!(draft.read().unwrap().colors, [[255, 137, 255]; 4]);

    let colors =
        [255.0, 255.0, 255.0, 255.0, 255.0, 0.0, 0.0, 255.0, 0.0, 255.0, 0.0, 255.0, 0.0, 0.0, 255.0, 255.0];
    let colors = draft.add(U8, "VEC4", &colors);
    draft.json["accessors"][colors]["normalized"] = json!(true);
    draft.primitive()["attributes"]["COLOR_0"] = json!(colors);
    let mixed = [[255, 137, 255], [255, 0, 0], [0, 137, 0], [0, 0, 255]];
    assert_eq!(draft.read().unwrap().colors, mixed);

    // Lines next to the triangles are left out, and the triangles keep their colours.
    let mut lines = draft.primitive().clone();
    lines["mode"] = json!(1);
    draft.json["meshes"][0]["primitives"].as_array_mut().unwrap().push(lines);
    assert_eq!(draft.read().unwrap().colors, mixed);
}

/// Colours of the four pixels of a picture, row by row.
const PIXELS: [[u8; 3]; 4] = [[10, 20, 30], [40, 50, 60], [70, 80, 90], [100, 110, 120]];

/// The square with a texture on it, whose picture has the given size and repeats `PIXELS`.
fn painted(format: ImageFormat, size: u32, texture: Value, places: &[f64]) -> Draft {
    let mut draft = Draft::square();
    let picture = RgbImage::from_fn(size, size, |x, y| Rgb(PIXELS[(2 * (y % 2) + x % 2) as usize]));
    let mut file = Cursor::new(Vec::new());
    picture.write_to(&mut file, format).unwrap();
    let places = draft.add(F32, "VEC2", places);
    draft.primitive()["attributes"]["TEXCOORD_1"] = json!(places);
    let start = draft.data.len();
    draft.data.extend(file.into_inner());
    draft.json["images"] = json!([{ "bufferView": draft.view(start) }]);
    draft.json["textures"] = json!([{ "source": 0 }]);
    draft.json["materials"] = json!([{ "pbrMetallicRoughness": { "baseColorTexture": texture } }]);
    draft.primitive()["material"] = json!(0);
    draft
}

#[test]
fn takes_colors_from_pictures() {
    let texture = json!({ "index": 0, "texCoord": 1 });
    // The third place is a whole picture further to the right, the last one is the very corner.
    let places = [0.0, 0.0, 0.75, 0.25, 1.25, -0.25, 1.0, 1.0];
    let png = painted(ImageFormat::Png, 2, texture.clone(), &places);
    assert_eq!(png.read().unwrap().colors, PIXELS);

    let mut webp = painted(ImageFormat::WebP, 2, texture, &places);
    webp.json["textures"] = json!([{ "extensions": { "EXT_texture_webp": { "source": 0 } } }]);
    assert_eq!(webp.read().unwrap().colors, PIXELS);
    webp.primitive()["attributes"].as_object_mut().unwrap().remove("TEXCOORD_1");
    assert_eq!(webp.read(), Err(MISSING.into()));
}

#[test]
fn moves_and_continues_pictures() {
    // Turned by 90 degrees, so that u runs down the picture and v to the right.
    let shift = json!({
        "offset": [0.25, 0.75], "rotation": std::f64::consts::FRAC_PI_2, "scale": [0.5, 1], "texCoord": 1
    });
    let texture = json!({ "index": 0, "extensions": { "KHR_texture_transform": shift } });
    let mut draft = painted(ImageFormat::Png, 2, texture, &[1.0, 0.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.5]);
    draft.json["extensionsRequired"] = json!(["KHR_texture_transform"]);
    assert_eq!(draft.read().unwrap().colors, PIXELS);

    // To the left and right the edge goes on, above and below the picture is mirrored.
    let places = [-0.7, 0.2, 5.3, 1.7, -0.3, 1.2, 1.3, -0.7];
    let mut draft = painted(ImageFormat::Png, 2, json!({ "index": 0, "texCoord": 1 }), &places);
    draft.json["samplers"] = json!([{ "wrapS": 33071, "wrapT": 33648 }]);
    draft.json["textures"][0]["sampler"] = json!(0);
    assert_eq!(draft.read().unwrap().colors, PIXELS);
}

/// Reading all points and the picture again for every part would take minutes.
#[test]
fn reads_shared_things_once() {
    let places = vec![0.0; 2 * 200_000];
    let mut draft = painted(ImageFormat::Png, 1000, json!({ "index": 0, "texCoord": 1 }), &places);
    let mut points = vec![0.0; 3 * 200_000];
    points[..9].copy_from_slice(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let points = draft.add(F32, "VEC3", &points);
    let corners = draft.add(U8, "SCALAR", &[0.0, 1.0, 2.0]);
    draft.json["accessors"][points]["bufferView"] = json!(points + 1);
    draft.json["accessors"][corners]["bufferView"] = json!(corners + 1);
    draft.primitive()["attributes"]["POSITION"] = json!(points);
    draft.primitive()["indices"] = json!(corners);
    // Two parts that take turns with two textures.
    draft.json["textures"] = json!([{ "source": 0 }, { "source": 0 }]);
    let mut material = draft.json["materials"][0].clone();
    material["pbrMetallicRoughness"]["baseColorTexture"]["index"] = json!(1);
    draft.json["materials"].as_array_mut().unwrap().push(material);
    let mut second = draft.primitive().clone();
    second["material"] = json!(1);
    draft.json["meshes"][0]["primitives"].as_array_mut().unwrap().push(second);
    draft.json["nodes"] = json!(vec![json!({ "mesh": 0 }); 20_000]);
    draft.json["scenes"][0]["nodes"] = json!((0..20_000).collect::<Vec<_>>());
    let mesh = draft.read().unwrap();
    assert_eq!((mesh.positions.len(), mesh.triangles.len()), (120_000, 40_000));
}

/// Reading the picture again for each of these materials would take minutes.
#[test]
fn reads_a_picture_once_however_many_things_share_it() {
    const COUNT: usize = 5000;
    let texture = json!({ "index": 0, "texCoord": 1 });
    let mut draft = painted(ImageFormat::Png, 2000, texture, &[0.0; 8]);
    let (material, part) = (draft.json["materials"][0].clone(), draft.primitive().clone());
    let numbered = |thing: &Value, number: &str| -> Value {
        let each = (0..COUNT).map(|index| {
            let mut thing = thing.clone();
            *thing.pointer_mut(number).unwrap() = json!(index);
            thing
        });
        each.collect()
    };
    draft.json["materials"] = numbered(&material, "/pbrMetallicRoughness/baseColorTexture/index");
    draft.json["meshes"][0]["primitives"] = numbered(&part, "/material");
    draft.json["textures"] = json!(vec![json!({ "source": 0 }); COUNT]);
    assert_eq!(draft.read().unwrap().triangles.len(), 2 * COUNT);

    // Now each texture has an image and a view of its own, all with the same bytes.
    draft.json["textures"] = numbered(&json!({ "source": 0 }), "/source");
    let views = draft.json["bufferViews"].as_array_mut().unwrap();
    let (first, last) = (views.len(), views.last().unwrap().clone());
    views.extend(vec![last; COUNT]);
    let images = (first..first + COUNT).map(|view| json!({ "bufferView": view }));
    draft.json["images"] = images.collect();
    assert_eq!(draft.read().unwrap().triangles.len(), 2 * COUNT);
}

#[test]
fn follows_the_bones() {
    let mut draft = Draft::square();
    // The second bone belongs to the first one. Before it moved, it was 1 above the origin of the mesh.
    let mut binds = [0.0; 32];
    for i in [0, 5, 10, 15, 16, 21, 26, 31] {
        binds[i] = 1.0;
    }
    binds[29] = -1.0;
    let binds = draft.add(F32, "MAT4", &binds);
    draft.json["accessors"][binds]["count"] = json!(2);
    draft.json["skins"] = json!([{ "joints": [1, 2], "inverseBindMatrices": binds }]);
    draft.json["nodes"] = json!([
        { "mesh": 0, "skin": 0, "translation": [100, 0, 0], "scale": [-1, 1, 1] },
        { "translation": [1, 0, 0], "children": [2] },
        { "translation": [0, 2, 0] },
    ]);
    draft.json["scenes"][0]["nodes"] = json!([0, 1]);
    let bones = draft.add(
        U8,
        "VEC4",
        &[0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
    );
    let weights = draft.add(
        F32,
        "VEC4",
        &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    );
    draft.primitive()["attributes"]["JOINTS_0"] = json!(bones);
    assert_eq!(draft.read(), Err(MISSING.into()));
    draft.primitive()["attributes"]["WEIGHTS_0"] = json!(weights);

    // The first point follows the first bone, the second one the second bone, the third one both. The last one has no
    // weights and follows its first bone.
    let mesh = draft.read().unwrap();
    let expected = [[1.0, 0.0, 0.0], [2.0, 0.0, 1.0], [1.0, 0.0, 1.5], [2.0, 0.0, 2.0]];
    assert_eq!(mesh.positions, expected.map(Vec3::from));
    // Its node is mirrored, which only turns the triangles.
    assert_eq!(mesh.triangles, [[0, 2, 1], [1, 2, 3]]);

    let mut short = Draft { json: draft.json.clone(), data: draft.data.clone() };
    short.json["accessors"][binds]["count"] = json!(1);
    assert_eq!(short.read(), Err(MISSING.into()));
    draft.json["scenes"][0]["nodes"] = json!([0]);
    assert_eq!(draft.read(), Err(MISSING.into()));
}

#[test]
fn says_what_it_cant_read() {
    let bytes = Draft::square().bytes();
    assert_eq!(read(&bytes[..bytes.len() - 1]), Err("it ends early".into()));
    assert_eq!(read(&bytes[..11]), Err("it's too short".into()));
    let mut old = bytes.clone();
    old[4] = 1;
    assert_eq!(read(&old), Err("it's glTF version 1; the app reads version 2".into()));

    let mut long = Draft::square();
    long.json["asset"] = json!(" ".repeat(LONGEST_JSON));
    assert_eq!(long.read(), Err("its description is far longer than a model needs".into()));

    let compressed =
        "its shape is compressed (KHR_draco_mesh_compression); export it again without compression";
    let unknown = "it needs KHR_magic, an extension of glTF that the app doesn't know";
    let copies = "it needs EXT_mesh_gpu_instancing, an extension of glTF that the app doesn't know";
    let shapes = "it mixes several shapes (morph targets or shape keys), which the app doesn't do; \
        apply them and export it again";
    let cases = [
        ("", "scenes", json!([]), "it has no scene"),
        ("", "extensionsRequired", json!(["KHR_draco_mesh_compression"]), compressed),
        ("", "extensionsRequired", json!(["KHR_magic"]), unknown),
        ("/nodes/0", "children", json!([0]), "some of its nodes contain themselves"),
        ("/nodes/0", "mesh", json!(7), MISSING),
        ("/nodes/0", "skin", json!(0), MISSING),
        ("/nodes/0", "extensions", json!({ "EXT_mesh_gpu_instancing": {} }), copies),
        ("/nodes/0", "weights", json!([0, 0.5]), shapes),
        ("/meshes/0", "weights", json!([1]), shapes),
        ("/meshes/0/primitives/0/attributes", "COLOR_0", json!(1), MISSING),
        ("/accessors/0", "count", json!(5), MISSING),
        ("/accessors/0", "sparse", json!({}), "it has sparse accessors, which the app doesn't read"),
        ("/accessors/0", "componentType", json!(7), "it has numbers of an unknown type, 7"),
        ("/bufferViews/0", "byteLength", json!(1000), MISSING),
        ("/bufferViews/0", "byteOffset", json!(u64::MAX), MISSING),
        ("/bufferViews/0", "buffer", json!(1), "a part of it is in another file"),
    ];
    for (place, name, value, reason) in cases {
        let mut draft = Draft::square();
        draft.add(F32, "VEC3", &[1.0; 9]);
        draft.json.pointer_mut(place).unwrap()[name] = value;
        assert_eq!(draft.read(), Err(reason.into()), "{place} {name}");
    }
    let mut draft = Draft::square();
    let indices = draft.add(U8, "SCALAR", &[0.0, 1.0, 4.0]);
    draft.primitive()["indices"] = json!(indices);
    assert_eq!(draft.read(), Err("a face refers to point 5, but there are only 4".into()));
}

#[test]
fn counts_copies_before_making_them() {
    let mut draft = Draft::square();
    let points = draft.add(F32, "VEC3", &[0.0; 3 * 1002]);
    draft.primitive()["attributes"]["POSITION"] = json!(points);
    draft.json["nodes"] = json!(vec![json!({ "mesh": 0 }); 30_000]);
    draft.json["scenes"][0]["nodes"] = json!((0..30_000).collect::<Vec<_>>());
    assert_eq!(draft.read(), Err(Fault::TooLarge(30_000_000)));

    let primitives = vec![draft.primitive().clone(); 10];
    draft.json["meshes"][0]["primitives"] = json!(primitives);
    assert_eq!(draft.read(), Err("it has more than 100000 parts".into()));
}
