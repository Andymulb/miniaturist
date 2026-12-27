use std::collections::HashMap;

use miniaturist_figure::Piece;
use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

use crate::net::Net;

/// Longest edge in mm where the figure shows its colours, see [`scale`].
const LONGEST: f32 = 0.35;

/// Longer edges than that are gone after so many rounds. Each of them halves the longest side of every triangle.
const ROUNDS: usize = 40;
/// No finer than that, whatever somebody brings.
const MOST_TRIANGLES: usize = 6_000_000;

/// The surface of a finished figure in triangles so small that a colour for each point shows every marking. Points are
/// double where two pieces meet, so that each of them has the colour of one piece.
#[derive(Clone, Debug)]
pub struct Fine {
    /// The surface. It has the shape of the figure to the last bit.
    pub mesh: Mesh,
    /// The piece that each point belongs to.
    pub pieces: Vec<Piece>,
    /// For the points that are new: the two between which each lies. Both come before it.
    between: Vec<[u32; 2]>,
    /// For each point of `mesh` its number before points were doubled.
    points: Vec<u32>,
}

impl Fine {
    /// Splits the triangles of the figure itself. `pieces` holds one value for each triangle. `height_mm` is the height of the
    /// figure without its base.
    pub fn new(finished: &Mesh, pieces: &[Piece], height_mm: f32) -> Self {
        let mut mesh = Mesh::new(finished.positions.clone(), finished.triangles.clone());
        let mut pieces = pieces.to_vec();
        let longest = LONGEST * scale(height_mm);
        let between = refine(&mut mesh, &mut pieces, |piece| piece == Piece::Figure, longest);
        let (points, triangles) = apart(&mesh, &pieces);
        let mut of_points = vec![Piece::Figure; points.len()];
        for (triangle, &piece) in triangles.iter().zip(&pieces) {
            triangle.iter().for_each(|&point| of_points[point as usize] = piece);
        }
        let positions = points.iter().map(|&point| mesh.positions[point as usize]).collect();
        Self { mesh: Mesh::new(positions, triangles), pieces: of_points, between, points }
    }

    /// For each point of [`Self::mesh`] its number before points were doubled.
    pub(crate) fn points(&self) -> &[u32] {
        &self.points
    }

    /// So many points there were before some were doubled. They come first.
    pub(crate) fn single_points(&self) -> usize {
        self.points.iter().zip(0..).take_while(|(point, number)| *point == number).count()
    }

    /// The point of the figure itself next to a place.
    pub fn nearest(&self, place: Vec3) -> Option<usize> {
        let far = |i: usize| (self.mesh.positions[i].distance_squared(place), i);
        let points = (0..self.pieces.len()).into_par_iter().filter(|&i| self.pieces[i] == Piece::Figure);
        points.map(far).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, i)| i)
    }

    /// The surface of the figure itself, without base and name.
    pub(crate) fn net(&self) -> Net {
        let mesh = &self.mesh;
        Net::new(mesh, |triangle| self.pieces[mesh.triangles[triangle][0] as usize] == Piece::Figure)
    }

    /// The normals of all points, from those of the points of the finished figure. So it looks as smooth as before.
    pub fn normals(&self, mut finished: Vec<Vec3>) -> Vec<Vec3> {
        for &[a, b] in &self.between {
            finished.push((finished[a as usize] + finished[b as usize]).normalize_or_zero());
        }
        self.points.iter().map(|&point| finished[point as usize]).collect()
    }
}

/// By how much lengths grow that go with the details of a figure. A high one shows the same as a usual one, only larger: its
/// raw model doesn't know more.
pub(crate) fn scale(height_mm: f32) -> f32 {
    const USUAL: f32 = 70.0;
    (height_mm / USUAL).max(1.0)
}

/// Splits edges longer than `longest` until there are none, on all triangles with a label that is wanted. Their neighbours are
/// split along with them, so a closed mesh stays closed. For each new point, it returns the two between which it lies.
pub(crate) fn refine<T: Copy>(
    mesh: &mut Mesh,
    labels: &mut Vec<T>,
    is_wanted: impl Fn(T) -> bool,
    longest: f32,
) -> Vec<[u32; 2]> {
    let mut between = Vec::new();
    for _ in 0..ROUNDS {
        if mesh.triangles.len() > MOST_TRIANGLES {
            break;
        }
        let mut middles = HashMap::new();
        let wanted = mesh.triangles.iter().zip(&*labels).filter(|(_, label)| is_wanted(**label));
        for (&[a, b, c], _) in wanted {
            // Only the longest side: a sliver split along all of them would fall into thousands.
            let length =
                |[a, b]: [u32; 2]| mesh.positions[a as usize].distance_squared(mesh.positions[b as usize]);
            let sides = [[a, b], [b, c], [c, a]].map(|[a, b]| [a.min(b), a.max(b)]);
            let [first, second, third] = sides.map(length);
            let side = match first.max(second).max(third) {
                far if far <= longest * longest => continue,
                far if far == first => sides[0],
                far if far == second => sides[1],
                _ => sides[2],
            };
            middles.entry(side).or_insert_with(|| {
                between.push(side);
                let [a, b] = side.map(|point| mesh.positions[point as usize]);
                mesh.positions.push(a.midpoint(b));
                mesh.positions.len() as u32 - 1
            });
        }
        if middles.is_empty() {
            break;
        }
        let mut triangles = Vec::with_capacity(2 * mesh.triangles.len());
        let mut new_labels = Vec::with_capacity(2 * mesh.triangles.len());
        for (&triangle, &label) in mesh.triangles.iter().zip(&*labels) {
            split(triangle, &middles, &mesh.positions, &mut triangles);
            new_labels.resize(triangles.len(), label);
        }
        (mesh.triangles, *labels) = (triangles, new_labels);
    }
    between
}

/// Splits a triangle at the points on its sides.
pub(crate) fn split(
    triangle: [u32; 3],
    middles: &HashMap<[u32; 2], u32>,
    at: &[Vec3],
    out: &mut Vec<[u32; 3]>,
) {
    let middle = |a: u32, b: u32| middles.get(&[a.min(b), a.max(b)]).copied();
    let length = |a: u32, b: u32| at[a as usize].distance_squared(at[b as usize]);
    let sides = |[a, b, c]: [u32; 3]| [middle(a, b), middle(b, c), middle(c, a)];
    // Turned so that the sides with a point come first.
    let [a, b, c] = triangle;
    let turned = [[a, b, c], [b, c, a], [c, a, b]];
    let first = turned.into_iter().find(|&turned| match sides(turned) {
        [_, None, Some(_)] => false,
        [first, _, _] => first.is_some(),
    });
    let [a, b, c] = first.unwrap_or(triangle);
    match sides([a, b, c]) {
        [Some(ab), Some(bc), Some(ca)] => {
            out.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        [Some(ab), Some(bc), None] => {
            out.push([ab, b, bc]);
            // The shorter way across the rest makes the better triangles.
            if length(a, bc) < length(ab, c) {
                out.extend([[a, ab, bc], [a, bc, c]]);
            } else {
                out.extend([[a, ab, c], [ab, bc, c]]);
            }
        }
        [Some(ab), ..] => out.extend([[a, ab, c], [ab, b, c]]),
        [None, ..] => out.push([a, b, c]),
    }
}

/// The points and triangles of a surface whose points are double where two pieces meet, so that these have sharp edges in
/// another colour. For each point, it tells its number on the surface.
pub fn apart(mesh: &Mesh, pieces: &[Piece]) -> (Vec<u32>, Vec<[u32; 3]>) {
    let mut points: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    // The first piece of each point, and the copies for all others.
    let mut first = vec![None; points.len()];
    let mut copies = HashMap::new();
    let triangles = mesh.triangles.iter().zip(pieces).map(|(triangle, &piece)| {
        triangle.map(|point| {
            if *first[point as usize].get_or_insert(piece) == piece {
                return point;
            }
            *copies.entry((point, piece as u8)).or_insert_with(|| {
                points.push(point);
                points.len() as u32 - 1
            })
        })
    });
    let triangles = triangles.collect();
    (points, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::on_base;

    #[test]
    fn small_triangles_keep_the_shape() {
        let painted = on_base("Mo", |_, _| 0);
        let (mut mesh, mut pieces) = (painted.mesh.clone(), painted.pieces.clone());
        let between = refine(&mut mesh, &mut pieces, |piece| piece == Piece::Figure, 0.35);
        assert_eq!(
            (between.len(), pieces.len()),
            (mesh.positions.len() - painted.mesh.positions.len(), mesh.triangles.len())
        );
        assert!(mesh.surface().is_closed() && !between.is_empty());
        assert!((mesh.volume() / painted.mesh.volume() - 1.0).abs() < 1e-5);
        assert!((mesh.area() / painted.mesh.area() - 1.0).abs() < 1e-5);
        let area = |mesh: &Mesh, pieces: &[Piece], wanted| {
            let of = mesh.triangles.iter().zip(pieces).filter(|(_, piece)| **piece == wanted);
            Mesh::new(mesh.positions.clone(), of.map(|(&triangle, _)| triangle).collect()).area()
        };
        for piece in [Piece::Figure, Piece::Base, Piece::Name] {
            let [before, after] = [area(&painted.mesh, &painted.pieces, piece), area(&mesh, &pieces, piece)];
            assert!((after / before - 1.0).abs() < 1e-4, "{piece:?}: {before} {after}");
        }
        for (&[a, b, c], _) in mesh.triangles.iter().zip(&pieces).filter(|it| *it.1 == Piece::Figure) {
            for (a, b) in [(a, b), (b, c), (c, a)] {
                assert!(mesh.positions[a as usize].distance(mesh.positions[b as usize]) <= 0.351);
            }
        }
    }

    #[test]
    fn each_point_belongs_to_one_piece() {
        let painted = on_base("Mo", |_, _| 0);
        let fine = Fine::new(&painted.mesh, &painted.pieces, 40.0);
        assert_eq!(fine.pieces.len(), fine.mesh.positions.len());
        for triangle in &fine.mesh.triangles {
            let [a, b, c] = triangle.map(|point| fine.pieces[point as usize]);
            assert!(a == b && b == c);
        }
        let mut joined = fine.mesh.clone();
        joined.weld();
        assert!(joined.surface().is_closed());
        let normals = fine.normals(painted.mesh.normals());
        assert_eq!(normals.len(), fine.mesh.positions.len());
        assert!(normals.iter().all(|normal| (normal.length() - 1.0).abs() < 1e-3));
    }

    #[test]
    fn a_large_figure_doesnt_get_more_triangles() {
        let painted = on_base("", |_, _| 0);
        let count = |scale: f32| {
            let mut mesh = painted.mesh.clone();
            mesh.positions.iter_mut().for_each(|at| *at *= scale);
            Fine::new(&mesh, &painted.pieces, 70.0 * scale).mesh.triangles.len()
        };
        assert_eq!(count(1.0), count(4.0));
    }
}
