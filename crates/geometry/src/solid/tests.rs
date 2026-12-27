use std::f32::consts::{PI, TAU};

use glam::{Affine3A, BVec3, UVec3, Vec2, Vec3, uvec3, vec3};
use proptest::{array::uniform3, collection::vec, prelude::*};

use super::{SolidError, difference, hull, import, simplify, simplify_pieces, union};
use crate::{Mesh, Surface};

/// Box between two corners.
pub fn cuboid(min: Vec3, max: Vec3) -> Mesh {
    let corners = (0..8).map(|i| Vec3::select(BVec3::new(i & 1 > 0, i & 2 > 0, i & 4 > 0), max, min));
    hull(&corners.collect::<Vec<_>>()).unwrap()
}

/// The mesh as it comes back from an STL file, which holds three corners per triangle and no numbers of points.
pub fn after_file(mesh: &Mesh) -> Mesh {
    let mut soup = Mesh::new(
        mesh.triangles.iter().flat_map(|&t| mesh.corners(t)).collect(),
        (0..mesh.triangles.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
    );
    soup.weld();
    soup
}

/// Ball around the origin whose points are spread evenly.
fn ball(points: u32, radius: f32) -> Mesh {
    let point = |i: u32| {
        let z = 1.0 - (2 * i + 1) as f32 / points as f32;
        let turn = i as f32 * PI * (3.0 - 5_f32.sqrt());
        Vec3::new(turn.cos() * (1.0 - z * z).sqrt(), turn.sin() * (1.0 - z * z).sqrt(), z) * radius
    };
    hull(&(0..points).map(point).collect::<Vec<_>>()).unwrap()
}

fn assert_closed(mesh: &Mesh) {
    assert_eq!(mesh.surface(), Surface::default());
    assert_eq!(after_file(mesh).surface(), Surface::default(), "after a file");
}

fn assert_solid(mesh: &Mesh, bodies: usize, volume: f64) {
    assert_closed(mesh);
    assert_eq!(mesh.body_labels().1, bodies);
    assert!((mesh.volume() - volume).abs() < 1e-4 * volume, "{} instead of {volume}", mesh.volume());
}

#[test]
fn bodies_that_touch_in_a_face_become_one() {
    let mut left = cuboid(Vec3::ZERO, Vec3::ONE);
    left.colors = vec![[200, 0, 0]; left.positions.len()];
    let joined = union(&[&left, &cuboid(Vec3::X, vec3(3.0, 1.0, 1.0))]).unwrap();
    assert_solid(&joined, 1, 3.0);
    assert!((joined.area() - 14.0).abs() < 1e-6, "a wall is left inside");
    assert!(joined.colors.is_empty());
}

#[test]
fn bodies_that_touch_in_an_edge_or_a_point_stay_closed_in_a_file() {
    let bottom = cuboid(Vec3::ZERO, Vec3::ONE);
    assert_solid(&union(&[&bottom, &cuboid(Vec3::ONE, Vec3::splat(2.0))]).unwrap(), 2, 2.0);
    let mut both = union(&[&bottom, &cuboid(vec3(1.0, 1.0, 0.0), vec3(2.0, 2.0, 1.0))]).unwrap();
    assert_solid(&both, 2, 2.0);
    // There, f32 can't tell places apart as well as here.
    both.transform(Affine3A::from_translation(Vec3::splat(100.0)));
    assert_solid(&both, 2, 2.0);
}

#[test]
fn a_gap_of_a_thousandth_of_a_millimetre_stays_open() {
    let floor = cuboid(Vec3::ZERO, vec3(30.0, 30.0, 3.0));
    let block = |bottom: f32| cuboid(vec3(10.0, 10.0, bottom), vec3(20.0, 20.0, 13.0));
    assert_solid(&union(&[&floor, &block(3.001)]).unwrap(), 2, 2700.0 + 999.9);
    assert_solid(&union(&[&floor, &block(2.999)]).unwrap(), 1, 3700.0);
}

#[test]
fn joins_a_figure_that_crosses_itself_with_base_and_letters() {
    let smooth = ball(20_000, 10.0);
    let mut figure = smooth.clone();
    // Every seventh point is moved about two edges far, as if it had been pulled onto the wrong fold.
    for (i, p) in figure.positions.iter_mut().enumerate().filter(|(i, _)| i % 7 == 0) {
        *p += vec3((i as f32).sin(), (1.3 * i as f32).sin(), (1.7 * i as f32).sin()) * 0.3;
    }
    let base = cuboid(vec3(-20.0, -20.0, -12.0), vec3(20.0, 20.0, -9.5));
    let letter = cuboid(vec3(-5.0, -18.0, -9.7), vec3(5.0, -16.0, -8.7));
    let expected = union(&[&smooth, &base, &letter]).unwrap().volume();
    assert!(expected > base.volume() + 16.0);

    assert!(import(&figure).unwrap().has_self_intersections());
    let joined = union(&[&figure, &base, &letter]).unwrap();
    assert_closed(&joined);
    assert!((joined.volume() / expected - 1.0).abs() < 0.01, "{} instead of {expected}", joined.volume());
    let light = simplify(&joined, 0.005).unwrap();
    assert_closed(&light);
    assert!((light.volume() / joined.volume() - 1.0).abs() < 1e-4);
}

#[test]
fn cuts_corners_holes_and_everything() {
    let block = cuboid(Vec3::ZERO, vec3(4.0, 4.0, 2.0));
    let cut = |min, max| difference(&block, &cuboid(min, max));
    assert_solid(&cut(vec3(3.0, 3.0, 1.0), vec3(4.0, 4.0, 2.0)).unwrap(), 1, 31.0);
    assert_solid(&cut(vec3(1.0, 1.0, 0.0), vec3(3.0, 3.0, 2.0)).unwrap(), 1, 24.0);
    assert_solid(&cut(vec3(1.0, -1.0, -1.0), vec3(3.0, 5.0, 3.0)).unwrap(), 2, 16.0);
    assert_solid(&cut(vec3(4.0, 0.0, 0.0), vec3(5.0, 4.0, 2.0)).unwrap(), 1, 32.0);
    assert_eq!(cut(Vec3::ZERO, vec3(4.0, 4.0, 2.0)), Err(SolidError::Empty));
}

#[test]
fn a_simplified_surface_stays_within_the_tolerance() {
    let (radius, tolerance) = (10.0, 0.02);
    let fine = ball(20_000, radius);
    let coarse = simplify(&fine, tolerance).unwrap();
    assert_closed(&coarse);
    assert!(coarse.triangles.len() < fine.triangles.len() / 2, "{}", coarse.triangles.len());

    let off_the_ball = |mesh: &Mesh| {
        let points = mesh.triangles.iter().flat_map(|&t| {
            let [a, b, c] = mesh.corners(t);
            [a, (a + b) / 2.0, (a + b + c) / 3.0]
        });
        points.map(|p| (p.length() - radius).abs()).fold(0.0, f32::max)
    };
    assert!(off_the_ball(&coarse) < tolerance + off_the_ball(&fine), "{}", off_the_ball(&coarse));
}

#[test]
fn steps_on_both_sides_of_a_plane_stay_if_they_are_higher_than_the_tolerance_together() {
    let block = |from, to, height| cuboid(vec3(from, 0.0, 0.0), vec3(to, 4.0, height));
    let stairs = union(&[&block(0.0, 1.0, 1.08), &block(1.0, 2.0, 0.92), &block(2.0, 8.0, 1.0)]).unwrap();
    assert_solid(&simplify(&stairs, 0.1).unwrap(), 1, 32.0);
}

/// Hull of points whose places are whole numbers.
fn chunk<const N: usize>(points: [[u8; 3]; N]) -> Mesh {
    hull(&points.map(|p| Vec3::from(p.map(f32::from)))).unwrap()
}

/// Each of these unions has triangles in one plane that share an edge and face opposite ways.
#[test]
fn a_body_that_folds_back_into_a_plane_loses_nothing_later() {
    let small = [
        chunk([[2, 1, 2], [1, 2, 2], [1, 0, 0], [0, 0, 0]]),
        chunk([[2, 1, 2], [0, 1, 2], [2, 0, 1], [2, 0, 0], [1, 0, 0]]),
    ];
    let large = [
        chunk([[0, 2, 1], [1, 0, 0], [3, 1, 1], [2, 3, 3]]),
        chunk([[0, 0, 0], [2, 1, 1], [3, 0, 0], [0, 0, 3]]),
    ];
    for (parts, volume) in [(small, 5.0 / 6.0), (large, 7.0 / 3.0)] {
        let body = union(&parts.each_ref()).unwrap();
        assert_solid(&body, 1, volume);
        assert_solid(&simplify(&body, 0.001).unwrap(), 1, volume);
        assert_solid(&union(&[&body, &cuboid(Vec3::splat(5.0), Vec3::splat(6.0))]).unwrap(), 2, volume + 1.0);
    }
}

#[test]
fn a_very_thin_wall_does_not_take_the_body_along() {
    let block = chunk([[2, 2, 0], [2, 1, 2], [0, 2, 0], [2, 1, 1], [0, 1, 1]]);
    let mut cut = chunk([[2, 2, 0], [2, 1, 0], [1, 1, 0], [2, 1, 2]]);
    cut.transform(Affine3A::from_translation(Vec3::X * 1e-5));
    let body = difference(&block, &cut).unwrap();
    assert_solid(&simplify(&body, 0.01).unwrap(), 1, 7.0 / 12.0);
}

#[test]
fn the_hull_ignores_points_inside_and_in_its_faces() {
    let grid: Vec<Vec3> =
        (0..41 * 41 * 41).map(|i| uvec3(i % 41, i / 41 % 41, i / 41 / 41).as_vec3() / 10.0).collect();
    let block = hull(&grid).unwrap();
    assert_solid(&block, 1, 64.0);
    assert_eq!((block.positions.len(), block.triangles.len()), (8, 12));
    assert!(block.positions.iter().all(|corner| grid.contains(corner)));
}

#[test]
fn flat_points_have_no_hull() {
    let circle: Vec<Vec3> =
        (0..100).map(|i| Vec3::from((Vec2::from_angle(i as f32 / 100.0 * TAU), 3.0))).collect();
    for points in [&circle[..], &circle[..3], &[Vec3::ONE; 9], &[]] {
        assert_eq!(hull(points), Err(SolidError::Empty));
    }
}

#[test]
fn a_body_that_is_inside_out_is_turned() {
    let block = cuboid(Vec3::ZERO, Vec3::splat(2.0));
    let mut other = cuboid(Vec3::ONE, Vec3::splat(3.0));
    other.invert();
    assert_solid(&union(&[&block, &other]).unwrap(), 1, 15.0);
    assert_solid(&difference(&block, &other).unwrap(), 1, 7.0);
    assert_solid(&simplify(&other, 0.1).unwrap(), 1, 8.0);
}

#[test]
fn flat_parts_change_nothing() {
    let block = cuboid(Vec3::ZERO, Vec3::ONE);
    let mut leaf = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::Y], vec![[0, 1, 2], [0, 2, 1]]);
    assert_eq!(union(&[&leaf]), Err(SolidError::Empty));
    assert_solid(&difference(&block, &leaf).unwrap(), 1, 1.0);
    leaf.append(&block);
    leaf.triangles.push([3, 3, 4]);
    assert_solid(&union(&[&leaf]).unwrap(), 1, 1.0);
}

#[test]
fn refuses_what_has_no_inside() {
    let good = cuboid(Vec3::ZERO, Vec3::ONE);
    let reason = |change: fn(&mut Mesh)| {
        let mut bad = good.clone();
        change(&mut bad);
        union(&[&good, &bad]).unwrap_err().to_string()
    };
    let missing = reason(|mesh| mesh.triangles.truncate(11));
    assert_eq!(missing, "the mesh isn't closed: 3 open, 0 crowded and 0 flipped edges");
    let flipped = reason(|mesh| mesh.triangles[0].reverse());
    assert_eq!(flipped, "the mesh isn't closed: 0 open, 0 crowded and 3 flipped edges");
    let endless = reason(|mesh| mesh.positions[0].x = f32::INFINITY);
    assert_eq!(endless, "the mesh isn't closed: a coordinate isn't a finite number");
    let unknown = reason(|mesh| mesh.triangles[0][0] = 8);
    assert_eq!(unknown, "the mesh isn't closed: a triangle refers to a point that doesn't exist");
    assert!(hull(&[Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z, Vec3::NAN]).is_err());
}

#[test]
fn an_empty_body_changes_nothing() {
    let block = cuboid(Vec3::ZERO, Vec3::ONE);
    let nothing = Mesh::default();
    assert_solid(&union(&[&nothing, &block]).unwrap(), 1, 1.0);
    assert_solid(&difference(&block, &nothing).unwrap(), 1, 1.0);
    let empty = [union(&[]), union(&[&nothing]), difference(&nothing, &block), simplify(&nothing, 0.1)];
    assert!(empty.iter().all(|result| *result == Err(SolidError::Empty)));
}

/// Box on a grid, from a corner and a size.
#[derive(Clone, Copy, Debug)]
struct Block(UVec3, UVec3);

impl Block {
    fn contains(&self, cell: UVec3) -> bool {
        cell.cmpge(self.0).all() && cell.cmplt(self.0 + self.1).all()
    }

    fn mesh(&self) -> Mesh {
        cuboid(self.0.as_vec3(), (self.0 + self.1).as_vec3())
    }
}

fn blocks() -> impl Strategy<Value = Vec<Block>> {
    let block =
        (uniform3(0..4_u32), uniform3(1..4_u32)).prop_map(|(min, size)| Block(min.into(), size.into()));
    vec(block, 2..7)
}

proptest! {
    /// Blocks on a grid touch in faces, edges and points all the time, and their volume can be counted.
    #[test]
    fn blocks_on_a_grid_add_up(blocks in blocks()) {
        let meshes: Vec<Mesh> = blocks.iter().map(Block::mesh).collect();
        let count = |inside: &dyn Fn(UVec3) -> bool| {
            (0..343).filter(|i| inside(uvec3(i % 7, i / 7 % 7, i / 49))).count() as f64
        };
        let joined = union(&meshes.iter().collect::<Vec<_>>()).unwrap();
        let expected = count(&|cell| blocks.iter().any(|block| block.contains(cell)));
        prop_assert!((joined.volume() - expected).abs() < 0.01, "{} of {expected}", joined.volume());
        prop_assert_eq!(after_file(&joined).surface(), Surface::default());

        let expected = count(&|cell| blocks[0].contains(cell) && !blocks[1].contains(cell));
        match difference(&meshes[0], &meshes[1]) {
            Ok(rest) => {
                prop_assert!((rest.volume() - expected).abs() < 0.01, "{} of {expected}", rest.volume());
                prop_assert_eq!(after_file(&rest).surface(), Surface::default());
            }
            Err(error) => prop_assert_eq!((error, expected), (SolidError::Empty, 0.0)),
        }
    }
}

#[test]
fn borders_between_pieces_stay_when_triangles_go() {
    let ball = ball(40_000, 10.0);
    let is_cap = |mesh: &Mesh, triangle: usize| {
        let [a, b, c] = mesh.corners(mesh.triangles[triangle]);
        (a + b + c).z > 15.0
    };
    let area = |mesh: &Mesh, pieces: &[u8]| {
        let cap = mesh.triangles.iter().zip(pieces).filter(|(_, piece)| **piece == 1);
        Mesh::new(mesh.positions.clone(), cap.map(|(&triangle, _)| triangle).collect()).area()
    };
    let (small, pieces) = simplify_pieces(&ball, |triangle| u8::from(is_cap(&ball, triangle)), 0.1).unwrap();
    assert_closed(&small);
    assert_eq!(pieces.len(), small.triangles.len());
    assert!(small.triangles.len() * 5 < ball.triangles.len(), "{}", small.triangles.len());
    let before: Vec<u8> = (0..ball.triangles.len()).map(|it| u8::from(is_cap(&ball, it))).collect();
    let (before, after) = (area(&ball, &before), area(&small, &pieces));
    assert!((after / before - 1.0).abs() < 0.02, "{before} {after}");
    let of_cap = small.triangles.iter().zip(&pieces).filter(|(_, piece)| **piece == 1);
    let lowest =
        of_cap.flat_map(|(&triangle, _)| small.corners(triangle)).map(|at| at.z).fold(10.0, f32::min);
    assert!((lowest - 5.0).abs() < 0.3, "{lowest}");
}
