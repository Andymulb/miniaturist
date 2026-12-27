//! A damaged file gives an error or a sound model, but never a panic, and never takes much memory.

use std::io::{Cursor, Write};

use image::{ImageFormat, RgbImage};
use miniaturist_geometry::{
    Mesh,
    files::{Format, read},
};
use peak_alloc::PeakAlloc;
use proptest::{
    collection::vec,
    prelude::*,
    sample::Index,
    test_runner::{Config, TestRunner},
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

/// Most memory in bytes for one of the small files below.
const MOST_MEMORY: usize = 5_000_000;

const PLY: &str = "ply
format ascii 1.0
comment made by hand
element vertex 5
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 2
property list uchar int vertex_indices
end_header
0 0 0 255 0 0
1 0 0 255 0 0
1 1 0 0 255 0
0 1 0 0 255 0
0.5 0.5 1.5e0 0 0 255
4 0 3 2 1
3 0 1 4
";

const STL: &str = "solid corner
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 1 0 0
vertex 0 1 0
endloop
endfacet
endsolid corner
";

const OBJ: &str = "o corner
v 0 0 0 1 0 0
v 1 0 0 1 0 0
v 1 1 0
v 0 1 0
f 1/1/1 2/2/1 3//1 4
f -4 -3 \\
-2
";

const GLTF: &str = r#"{
    "extensionsRequired": ["KHR_mesh_quantization"], "scene": 0, "scenes": [{ "nodes": [0, 2] }],
    "nodes": [
        { "children": [1], "translation": [1, 2, 3], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1] },
        { "mesh": 0, "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 0, 0, 1] },
        { "mesh": 0, "skin": 0 }
    ],
    "skins": [{ "joints": [0, 1], "inverseBindMatrices": 4 }],
    "meshes": [{ "primitives": [{
        "attributes": { "POSITION": 0, "TEXCOORD_0": 1, "COLOR_0": 2, "JOINTS_0": 5, "WEIGHTS_0": 2 },
        "indices": 3, "material": 0, "mode": 5
    }] }],
    "materials": [{ "pbrMetallicRoughness": {
        "baseColorFactor": [1, 0.5, 1, 1], "baseColorTexture": { "index": 0, "texCoord": 0, "extensions": {
            "KHR_texture_transform": { "offset": [0.5, 0], "rotation": 1.5, "scale": [2, 1] }
        } }
    } }],
    "textures": [{ "source": 0, "sampler": 0 }], "samplers": [{ "wrapS": 33071, "wrapT": 33648 }],
    "images": [{ "bufferView": 2, "mimeType": "image/png" }],
    "accessors": [
        { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" },
        { "bufferView": 0, "byteOffset": 12, "componentType": 5126, "count": 4, "type": "VEC2" },
        { "bufferView": 0, "byteOffset": 20, "componentType": 5121, "normalized": true, "count": 4, "type": "VEC4" },
        { "bufferView": 1, "componentType": 5123, "count": 4, "type": "SCALAR" },
        { "bufferView": 2, "byteOffset": 200, "componentType": 5126, "count": 2, "type": "MAT4" },
        { "bufferView": 2, "byteOffset": 200, "componentType": 5121, "count": 4, "type": "VEC4" }
    ],
    "bufferViews": [
        { "buffer": 0, "byteLength": 96, "byteStride": 24 },
        { "buffer": 0, "byteOffset": 96, "byteLength": 8 },
        { "buffer": 0, "byteOffset": 104, "byteLength": 396 }
    ]
}"#;

const MODEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="inch" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
    <metadata name="Title">A corner &amp; more</metadata>
    <resources>
        <object id="1" type="model"><mesh>
            <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
            <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
        </mesh></object>
        <object id="2"><components>
            <component objectid="1"/><component objectid="1" transform="1 0 0 0 1 0 0 0 1 5 0 0"/>
        </components></object>
    </resources>
    <build><item objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 5"/></build>
</model>"#;

/// Something to damage, and how it becomes a file.
type Sample = (Format, Vec<u8>, fn(&[u8]) -> Vec<u8>);

fn samples() -> Vec<Sample> {
    let as_it_is = |bytes: &[u8]| bytes.to_vec();
    vec![
        (Format::Ply, PLY.into(), as_it_is),
        (Format::Ply, binary_ply(), as_it_is),
        (Format::Stl, STL.into(), as_it_is),
        (Format::Stl, binary_stl(), as_it_is),
        (Format::Obj, OBJ.into(), as_it_is),
        (Format::Glb, glb(GLTF.as_bytes()), as_it_is),
        (Format::Glb, GLTF.into(), glb),
        (Format::ThreeMf, package(MODEL.as_bytes()), as_it_is),
        (Format::ThreeMf, MODEL.into(), package),
    ]
}

fn binary_ply() -> Vec<u8> {
    let head = "ply\nformat binary_big_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\n\
        property float z\nelement face 1\nproperty list int int vertex_indices\nend_header\n";
    let points = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(f32::to_be_bytes).concat();
    [head.into(), points, [3, 0, 1, 2].map(i32::to_be_bytes).concat()].concat()
}

fn binary_stl() -> Vec<u8> {
    let numbers =
        [0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(f32::to_le_bytes).concat();
    [vec![0; 80], vec![1, 0, 0, 0], numbers, vec![0; 2]].concat()
}

/// A GLB with a strip of two triangles, whose points have places in a picture and colours.
fn glb(json: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    for [x, y] in [[0f32, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        data.extend([x, y, 0.0, x, y].map(f32::to_le_bytes).concat());
        data.extend([255, 128, 0, 0]);
    }
    data.extend([0u16, 1, 2, 3].map(u16::to_le_bytes).concat());
    let mut picture = Cursor::new(Vec::new());
    RgbImage::new(4, 4).write_to(&mut picture, ImageFormat::Png).unwrap();
    data.extend(picture.into_inner());
    data.resize(500, 0);

    let number = |number: usize| (number as u32).to_le_bytes();
    let head = [b"glTF".as_slice(), &number(2), &number(28 + json.len() + data.len())].concat();
    [&head, number(json.len()).as_slice(), b"JSON", json, &number(data.len()), b"BIN\0", &data].concat()
}

fn package(model: &[u8]) -> Vec<u8> {
    let relations = br#"<Relationships><Relationship Target="/3D/3dmodel.model"
        Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#;
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [("_rels/.rels", relations.as_slice()), ("3D/3dmodel.model", model)] {
        archive.start_file(name, SimpleFileOptions::default()).unwrap();
        archive.write_all(content).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

/// Places where some bytes are replaced by others, and how much of the end is missing.
fn damage() -> impl Strategy<Value = (Vec<(Index, usize, Vec<u8>)>, Index)> {
    let byte = prop_oneof![any::<u8>(), b'0'..=b'9', Just(0), Just(255)];
    let change = (any::<Index>(), 0..5usize, vec(byte, 0..5));
    (vec(change, 0..5), any::<Index>())
}

/// True if every corner has a point, and if all points have a colour or none.
fn is_sound(mesh: Mesh) -> bool {
    let points = mesh.positions.len();
    mesh.triangles.as_flattened().iter().all(|&i| (i as usize) < points)
        && [0, points].contains(&mesh.colors.len())
}

#[test]
fn damaged_files_do_no_harm() {
    for (format, content, pack) in samples() {
        read(&pack(&content), format).unwrap();
        let mut runner =
            TestRunner::new(Config { cases: 2000, failure_persistence: None, ..Config::default() });
        let result = runner.run(&damage(), |(changes, end)| {
            let mut content = content.clone();
            if changes.is_empty() {
                content.truncate(end.index(content.len()));
            }
            for (at, removed, added) in changes {
                let at = at.index(content.len());
                content.splice(at..(at + removed).min(content.len()), added);
            }
            let bytes = pack(&content);
            let before = MEMORY.current_usage();
            MEMORY.reset_peak_usage();
            let mesh = read(&bytes, format);
            let used = MEMORY.peak_usage() - before;
            prop_assert!(used < MOST_MEMORY, "{used} bytes");
            prop_assert!(mesh.is_err() || mesh.is_ok_and(is_sound));
            Ok(())
        });
        result.unwrap_or_else(|error| panic!("{format}: {error}"));
    }
}
