//! What is written to a file comes back when the file is read.

use std::{env, fs, io::Cursor, path::PathBuf, time::Instant};

use miniaturist_geometry::{
    Mesh,
    files::{Format, read, write_3mf, write_ply, write_stl},
};
use proptest::{
    collection::vec,
    num::f32::{NORMAL, SUBNORMAL, ZERO},
    prelude::*,
};

/// Writes a mesh in every format and reads it again.
fn survives_every_file(mut mesh: Mesh) {
    let mut ply = Vec::new();
    write_ply(&mesh, &mut ply).unwrap();
    assert!(read(&ply, Format::Ply).unwrap() == mesh);

    // Only PLY keeps colours.
    mesh.colors.clear();
    let mut threemf = Cursor::new(Vec::new());
    write_3mf(&mesh, None, "Any", "", &mut threemf).unwrap();
    assert!(read(threemf.get_ref(), Format::ThreeMf).unwrap() == mesh);

    // STL has no list of points. They come back in the order in which the triangles use them.
    let mut stl = Vec::new();
    write_stl(&mesh, &mut stl).unwrap();
    assert!(read(&stl, Format::Stl).unwrap() == mesh.with_triangles(mesh.triangles.clone()));
}

prop_compose! {
    /// Any mesh that `read` could have returned: every point has a place of its own and a triangle.
    fn meshes()(
        points in vec((NORMAL | SUBNORMAL | ZERO, NORMAL, -100f32..100.0), 3..50),
        colored in any::<bool>(),
        corners in vec([0u32..50, 0u32..50, 0u32..50], 1..100),
    ) -> Mesh {
        let count = points.len() as u32;
        let colors = if colored { (0..points.len()).map(|i| [i as u8, 255 - i as u8, 7]).collect() } else { vec![] };
        let positions = points.into_iter().map(Into::into).collect();
        let triangles = corners.into_iter().map(|t| t.map(|i| i % count)).collect();
        let mut mesh = Mesh { positions, triangles, colors };
        mesh.weld();
        mesh.with_triangles(mesh.triangles.clone())
    }
}

proptest! {
    #[test]
    fn meshes_survive_a_file(mesh in meshes().prop_filter("no triangle", |mesh| !mesh.is_empty())) {
        survives_every_file(mesh);
    }
}

/// `MINIATURIST_REFERENCE` names a folder. This reads every 3D file in it and in the folders below:
///
/// ```sh
/// MINIATURIST_REFERENCE=/path cargo test --release -p miniaturist-geometry --test files -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs models in MINIATURIST_REFERENCE"]
fn real_models_survive_a_file() {
    let mut folders = vec![PathBuf::from(env::var("MINIATURIST_REFERENCE").expect("MINIATURIST_REFERENCE"))];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if let Some(format) = Format::detect(&path.to_string_lossy(), &[]) {
                let bytes = fs::read(&path).unwrap();
                let start = Instant::now();
                let mesh = read(&bytes, format).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                println!("{format}, {} triangles, {:.0?}", mesh.triangles.len(), start.elapsed());
                survives_every_file(mesh);
            }
        }
    }
}
