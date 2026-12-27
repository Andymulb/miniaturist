//! Compares the grid functions with SciPy and scikit-image. `fixtures/README.md` tells how their results were made.

use std::fs::File;
use std::io::Read;

use glam::{UVec3, Vec3};
use miniaturist_geometry::Grid;
use miniaturist_geometry::voxel::{
    Neighbors, Parts, blur, distance_squared, enclosed, fill_holes, keep_largest, parts, parts_in_layers,
    solid_cells, surface_cells, to_mesh,
};
use rayon::ThreadPoolBuilder;
use zip::ZipArchive;

const SIZES: [(&str, UVec3); 2] = [("noise", UVec3::new(26, 17, 18)), ("body", UVec3::new(40, 22, 34))];

/// The reference results, which NumPy has written.
struct Reference(ZipArchive<File>);

impl Reference {
    fn open() -> Self {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/voxel.npz");
        Self(ZipArchive::new(File::open(path).unwrap()).unwrap())
    }

    /// Reads an array, making each value from its bytes.
    fn read<const N: usize, T>(&mut self, name: &str, value: fn([u8; N]) -> T) -> Vec<T> {
        let mut bytes = Vec::new();
        self.0.by_name(&format!("{name}.npy")).unwrap().read_to_end(&mut bytes).unwrap();
        // Before the values there is a text, and before that its length, as the last two of ten bytes.
        let start = 10 + usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        bytes[start..].as_chunks().0.iter().map(|&bytes| value(bytes)).collect()
    }

    fn cells(&mut self, name: &str) -> Vec<bool> {
        self.read(name, |[value]| value == 1)
    }

    fn numbers(&mut self, name: &str) -> Vec<u32> {
        self.read(name, u32::from_le_bytes)
    }

    /// The grid itself. The middle of its first cell is at 0, as in scikit-image.
    fn grid(&mut self, name: &str, size: UVec3) -> Grid<bool> {
        Grid { size, origin: Vec3::splat(-0.5), pitch: 1.0, cells: self.cells(&format!("{name}/cells")) }
    }
}

fn changed(set: &Grid<bool>, change: fn(&mut Grid<bool>)) -> Grid<bool> {
    let mut set = set.clone();
    change(&mut set);
    set
}

#[test]
fn distances_match_scipy() {
    let mut reference = Reference::open();
    for (name, size) in SIZES {
        let set = reference.grid(name, size);
        assert!(distance_squared(&set).cells == reference.numbers(&format!("{name}/distance")));
    }
}

#[test]
fn filled_holes_match_scipy() {
    let mut reference = Reference::open();
    for (name, size) in SIZES {
        let set = reference.grid(name, size);
        assert!(changed(&set, fill_holes).cells == reference.cells(&format!("{name}/filled")));
    }
}

#[test]
fn parts_match_scipy() {
    let mut reference = Reference::open();
    for (name, size) in SIZES {
        let set = reference.grid(name, size);
        let mut check = |found: Parts, array: &str| {
            let labels = reference.numbers(&format!("{name}/{array}"));
            assert!(found.labels.cells == labels);
            for (part, &size) in (1..).zip(&found.sizes) {
                assert_eq!(size, labels.iter().filter(|&&label| label == part).count());
            }
        };
        check(parts(&set, Neighbors::Faces), "parts_faces");
        check(parts(&set, Neighbors::All), "parts_all");
        check(parts_in_layers(&set), "parts_in_layers");
    }
}

#[test]
fn enclosed_places_match_numpy() {
    let mut reference = Reference::open();
    for (name, size) in SIZES {
        let set = reference.grid(name, size);
        let share = |[directions]: [u8; 1]| f32::from(directions) / 26.0;
        assert!(enclosed(&set).cells == reference.read(&format!("{name}/enclosed"), share));
    }
}

#[test]
fn blurred_values_match_scipy() {
    let mut reference = Reference::open();
    for ((name, size), sigma) in SIZES.into_iter().zip([1.5, 0.6]) {
        let values = |[directions]: [u8; 1]| f32::from(u8::from(directions > 13));
        let inside = reference.read(&format!("{name}/enclosed"), values);
        let blurred = blur(&reference.grid(name, size).with_cells(inside), sigma);
        let expected = reference.read(&format!("{name}/blurred"), f32::from_le_bytes);
        assert_eq!(blurred.cells.len(), expected.len());
        assert!(blurred.cells.iter().zip(expected).all(|(value, expected)| (value - expected).abs() < 1e-6));
    }
}

#[test]
fn surface_matches_scikit_image() {
    let mut reference = Reference::open();
    let (name, size) = SIZES[1];
    let cells = reference.read(&format!("{name}/blurred"), f32::from_le_bytes);
    let mesh = to_mesh(&reference.grid(name, size).with_cells(cells));
    let coordinates = reference.read(&format!("{name}/points"), f32::from_le_bytes);
    let points: Vec<_> = coordinates.as_chunks().0.iter().map(|&point| Vec3::from_array(point)).collect();
    let all_in = |points: &[Vec3], others: &[Vec3]| {
        points.iter().all(|point| others.iter().any(|other| point.distance(*other) < 1e-5))
    };
    assert_eq!(mesh.positions.len(), points.len());
    assert!(all_in(&mesh.positions, &points) && all_in(&points, &mesh.positions));
    assert_eq!(mesh.triangles.len(), reference.numbers(&format!("{name}/triangles"))[0] as usize);
}

#[test]
fn results_do_not_depend_on_the_number_of_threads() {
    let mut reference = Reference::open();
    for (name, size) in SIZES {
        let set = reference.grid(name, size);
        let results = || {
            let values = set.cells.iter().map(|&cell| f32::from(u8::from(cell)));
            let mesh = to_mesh(&blur(&set.with_cells(values.collect()), 0.6));
            let grids = [
                surface_cells(&mesh, 0.4, 2).unwrap(),
                solid_cells(&mesh, 0.4, 2).unwrap(),
                changed(&set, keep_largest),
                changed(&set, fill_holes),
            ];
            let labels = [parts(&set, Neighbors::Faces), parts(&set, Neighbors::All), parts_in_layers(&set)];
            let labels = labels.map(|parts| (parts.labels, parts.sizes));
            (mesh, grids, labels, distance_squared(&set), enclosed(&set))
        };
        let with_threads =
            |count| ThreadPoolBuilder::new().num_threads(count).build().unwrap().install(results);
        let expected = with_threads(1);
        for count in [2, 3, 8, 8, 8] {
            assert!(with_threads(count) == expected);
        }
    }
}
