//! Joins real figures with a plate, thins them out and cuts the plate off again, to see that they stay closed and to
//! measure the time.
//!
//! `MINIATURIST_REFERENCE` names a folder. Every binary STL file in it, or in a folder below, that holds a closed mesh
//! is used:
//!
//! ```sh
//! MINIATURIST_REFERENCE=/path cargo test --release -p miniaturist-geometry --test solid -- --ignored --nocapture
//! ```

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use glam::{BVec3, Vec3};
use miniaturist_geometry::{Mesh, solid::*};

#[test]
#[ignore = "needs models in MINIATURIST_REFERENCE"]
fn real_figures_stay_closed() {
    let folder = env::var("MINIATURIST_REFERENCE").expect("MINIATURIST_REFERENCE");
    let one_thread = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    let figures: Vec<Mesh> = stl_files(folder.as_ref()).iter().map(|file| read(file)).collect();
    assert!(!figures.is_empty(), "no STL file");
    for figure in figures.iter().filter(|mesh| mesh.surface().is_closed()) {
        let plate = plate_under(figure);
        let (to_join, joined) = timed(|| union(&[figure, &plate]).unwrap());
        let (to_simplify, light) = timed(|| simplify(&joined, 0.005).unwrap());
        let (to_cut, rest) = timed(|| difference(&light, &plate).unwrap());
        let (to_wrap, skin) = timed(|| hull(&figure.positions).unwrap());
        println!(
            "{} triangles, joined {} in {to_join:.1?}, simplified {} in {to_simplify:.1?}, cut in {to_cut:.1?}, hull {} in \
             {to_wrap:.1?}",
            figure.triangles.len(),
            joined.triangles.len(),
            light.triangles.len(),
            skin.triangles.len()
        );
        for mesh in [&joined, &light, &rest, &skin] {
            assert!(mesh.surface().is_closed());
            assert!(from_corners(corners(mesh)).surface().is_closed(), "open after it was written to a file");
        }
        let slack = 0.005 * joined.area();
        assert!((light.volume() - joined.volume()).abs() < slack);
        assert!((light.volume() - plate.volume() - rest.volume()).abs() < slack);
        assert!(skin.volume() > figure.volume());
        assert!(one_thread.install(|| union(&[figure, &plate]).unwrap()) == joined);
    }
}

/// A box that is a little wider than the figure and reaches into its lower end.
fn plate_under(figure: &Mesh) -> Mesh {
    let bounds = figure.bounds().unwrap();
    let min = bounds.min - bounds.size() * 0.05;
    let max = bounds.max.with_z(bounds.min.z) + bounds.size() * 0.05;
    let corners = (0..8).map(|i| Vec3::select(BVec3::new(i & 1 > 0, i & 2 > 0, i & 4 > 0), max, min));
    hull(&corners.collect::<Vec<_>>()).unwrap()
}

fn timed<T>(work: impl FnOnce() -> T) -> (Duration, T) {
    let start = Instant::now();
    let result = work();
    (start.elapsed(), result)
}

fn stl_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(stl_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "stl") {
            files.push(path);
        }
    }
    files
}

/// Reads a binary STL file: a head of 84 bytes, then per triangle the normal, the three corners and two spare bytes.
fn read(file: &Path) -> Mesh {
    let bytes = fs::read(file).unwrap();
    let numbers: Vec<f32> = bytes[84..]
        .as_chunks::<50>()
        .0
        .iter()
        .flat_map(|triangle| triangle[12..48].as_chunks().0)
        .map(|&number| f32::from_le_bytes(number))
        .collect();
    from_corners(numbers.as_chunks().0.iter().map(|&corner| Vec3::from_array(corner)).collect())
}

fn corners(mesh: &Mesh) -> Vec<Vec3> {
    mesh.triangles.iter().flat_map(|&t| mesh.corners(t)).collect()
}

/// The mesh of an STL file, which holds three corners per triangle and doesn't say which of them are the same.
fn from_corners(corners: Vec<Vec3>) -> Mesh {
    let triangles = (0..corners.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    let mut mesh = Mesh::new(corners, triangles);
    mesh.weld();
    mesh
}
