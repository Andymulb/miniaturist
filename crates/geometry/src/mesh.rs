use std::collections::HashMap;

use glam::{Affine3A, DVec3, Vec3};
use rayon::prelude::*;

/// A triangle mesh whose triangles share their corner points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// Corner points.
    pub positions: Vec<Vec3>,
    /// Three indices into `positions` per triangle, counter-clockwise when seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// One sRGB colour per point, or empty when the mesh has no colour.
    pub colors: Vec<[u8; 3]>,
}

/// The smallest box around something, parallel to the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Corner with the smallest coordinates.
    pub min: Vec3,
    /// Corner with the largest coordinates.
    pub max: Vec3,
}

impl Bounds {
    /// Box around some points; `None` if there are none.
    pub fn of(points: &[Vec3]) -> Option<Self> {
        let first = *points.first()?;
        Some(
            points
                .iter()
                .fold(Self { min: first, max: first }, |b, &p| Self { min: b.min.min(p), max: b.max.max(p) }),
        )
    }

    /// Edge lengths.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// Middle of the box.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) / 2.0
    }
}

/// How the triangles of a mesh hang together, counted over its edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    /// Edges with only one triangle: the rim of a hole.
    pub open_edges: usize,
    /// Edges with more than two triangles.
    pub crowded_edges: usize,
    /// Edges whose two triangles face opposite ways.
    pub flipped_edges: usize,
}

impl Surface {
    /// True if the mesh encloses a volume without gaps, which slicers call "watertight".
    pub fn is_closed(&self) -> bool {
        *self == Self::default()
    }
}

impl Mesh {
    /// Mesh without colours.
    pub fn new(positions: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Self {
        Self { positions, triangles, colors: Vec::new() }
    }

    /// True if there is no triangle.
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Box around all points; `None` for a mesh without points.
    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::of(&self.positions)
    }

    /// The three corners of a triangle.
    pub fn corners(&self, triangle: [u32; 3]) -> [Vec3; 3] {
        triangle.map(|i| self.positions[i as usize])
    }

    /// Surface area in mm².
    pub fn area(&self) -> f64 {
        self.triangles
            .par_iter()
            .map(|&t| {
                let [a, b, c] = self.corners(t).map(|p| p.as_dvec3());
                (b - a).cross(c - a).length() / 2.0
            })
            .collect::<Vec<_>>()
            .iter()
            .sum()
    }

    /// Enclosed volume in mm³. Negative if the triangles face inwards; only meaningful for a closed mesh.
    pub fn volume(&self) -> f64 {
        self.volume_and_center().0
    }

    /// Volume in mm³ and centre of mass of a closed mesh.
    pub fn volume_and_center(&self) -> (f64, DVec3) {
        let origin = self.positions.first().map_or(DVec3::ZERO, |p| p.as_dvec3());
        let parts: Vec<(f64, DVec3)> = self
            .triangles
            .par_chunks(4096)
            .map(|chunk| {
                chunk.iter().fold((0.0, DVec3::ZERO), |(volume, moment), &t| {
                    let [a, b, c] = self.corners(t).map(|p| p.as_dvec3() - origin);
                    let v = a.dot(b.cross(c)) / 6.0;
                    (volume + v, moment + (a + b + c) * (v / 4.0))
                })
            })
            .collect();
        let (volume, moment) = parts.iter().fold((0.0, DVec3::ZERO), |(v, m), p| (v + p.0, m + p.1));
        let center = if volume.abs() > f64::EPSILON { origin + moment / volume } else { origin };
        (volume, center)
    }

    /// Unit normal per point, averaged over its triangles by area.
    pub fn normals(&self) -> Vec<Vec3> {
        let mut sums = vec![Vec3::ZERO; self.positions.len()];
        for &t in &self.triangles {
            let [a, b, c] = self.corners(t);
            let n = (b - a).cross(c - a);
            for i in t {
                sums[i as usize] += n;
            }
        }
        sums.into_par_iter().map(Vec3::normalize_or_zero).collect()
    }

    /// The place on the surface that is nearest to a point. `None` if there is no surface.
    pub fn nearest(&self, point: Vec3) -> Option<Vec3> {
        self.nearest_triangle(point).map(|triangle| nearest_on(self.corners(self.triangles[triangle]), point))
    }

    /// The number of the triangle that is nearest to a point, the first one of several. `None` if there is no surface.
    pub fn nearest_triangle(&self, point: Vec3) -> Option<usize> {
        let far = |triangle| nearest_on(self.corners(triangle), point).distance_squared(point);
        let all = self.triangles.par_iter().enumerate().map(|(index, &triangle)| (far(triangle), index));
        all.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, index)| index)
    }

    /// Moves every point. A mirroring transform also turns the triangles, so that they keep facing outwards.
    pub fn transform(&mut self, by: Affine3A) {
        self.positions.par_iter_mut().for_each(|p| *p = by.transform_point3(*p));
        if by.matrix3.determinant() < 0.0 {
            self.invert();
        }
    }

    /// Turns the mesh inside out.
    pub fn invert(&mut self) {
        self.triangles.par_iter_mut().for_each(|t| t.swap(1, 2));
    }

    /// Counts open, crowded and flipped edges.
    pub fn surface(&self) -> Surface {
        let mut edges: Vec<(u32, u32, bool)> = self
            .triangles
            .par_iter()
            .flat_map_iter(|&[a, b, c]| [(a, b), (b, c), (c, a)])
            .map(|(a, b)| (a.min(b), a.max(b), a < b))
            .collect();
        edges.par_sort_unstable();
        edges.chunk_by(|x, y| x.0 == y.0 && x.1 == y.1).fold(Surface::default(), |mut s, uses| {
            match uses {
                [_] => s.open_edges += 1,
                [x, y] => s.flipped_edges += usize::from(x.2 == y.2),
                _ => s.crowded_edges += 1,
            }
            s
        })
    }

    /// Number of the connected body for each triangle (triangles are connected by a shared edge), and how many there are.
    /// Bodies are numbered in the order of their first triangle.
    pub fn body_labels(&self) -> (Vec<u32>, usize) {
        let mut edges: Vec<(u32, u32, u32)> = self
            .triangles
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, &[a, b, c])| {
                [(a, b), (b, c), (c, a)].map(|(a, b)| (a.min(b), a.max(b), i as u32))
            })
            .collect();
        edges.par_sort_unstable();
        let same_edge = |pair: &&[(u32, u32, u32)]| (pair[0].0, pair[0].1) == (pair[1].0, pair[1].1);
        let links = edges.windows(2).filter(same_edge).map(|pair| [pair[0].2, pair[1].2]);
        let mut names = HashMap::new();
        let name = |first: u32| {
            let next = names.len() as u32;
            *names.entry(first).or_insert(next)
        };
        let labels = connected(self.triangles.len(), links).into_iter().map(name).collect();
        (labels, names.len())
    }

    /// The connected bodies as separate meshes, in the order of their first triangle.
    pub fn bodies(&self) -> Vec<Mesh> {
        let (labels, count) = self.body_labels();
        self.split(&labels, count)
    }

    /// Splits it into as many meshes as there are labels, one label for each triangle. The triangles keep their order.
    pub fn split(&self, labels: &[u32], count: usize) -> Vec<Mesh> {
        let mut chosen = vec![Vec::new(); count];
        for (t, &label) in self.triangles.iter().zip(labels) {
            chosen[label as usize].push(*t);
        }
        chosen.into_iter().map(|triangles| self.with_triangles(triangles)).collect()
    }

    /// Mesh of some triangles of this one, without the points that are no longer used.
    pub fn with_triangles(&self, mut triangles: Vec<[u32; 3]>) -> Mesh {
        let mut new_index = HashMap::with_capacity(triangles.len() / 2);
        let mut mesh = Mesh::default();
        for i in triangles.iter_mut().flatten() {
            *i = *new_index.entry(*i).or_insert_with(|| {
                mesh.positions.push(self.positions[*i as usize]);
                if let Some(&color) = self.colors.get(*i as usize) {
                    mesh.colors.push(color);
                }
                mesh.positions.len() as u32 - 1
            });
        }
        mesh.triangles = triangles;
        mesh
    }

    /// Joins points that lie at exactly the same place and drops triangles that lose a corner by it.
    pub fn weld(&mut self) {
        let mut seen = HashMap::with_capacity(self.positions.len());
        let mut kept = Mesh::default();
        let new_index: Vec<u32> = (0..self.positions.len())
            .map(|i| {
                let p = self.positions[i];
                *seen.entry((p + 0.0).to_array().map(f32::to_bits)).or_insert_with(|| {
                    kept.positions.push(p);
                    if let Some(&color) = self.colors.get(i) {
                        kept.colors.push(color);
                    }
                    kept.positions.len() as u32 - 1
                })
            })
            .collect();
        kept.triangles = self
            .triangles
            .iter()
            .map(|t| t.map(|i| new_index[i as usize]))
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect();
        *self = kept;
    }

    /// Adds the points and triangles of another mesh without joining the two. Colours survive only if both have them.
    pub fn append(&mut self, other: &Mesh) {
        let has_colors = |mesh: &Mesh| mesh.positions.is_empty() || !mesh.colors.is_empty();
        let colored = has_colors(self) && has_colors(other);
        let offset = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles.extend(other.triangles.iter().map(|t| t.map(|i| i + offset)));
        if colored {
            self.colors.extend_from_slice(&other.colors);
        } else {
            self.colors.clear();
        }
    }
}

/// The place on a triangle that is nearest to a point.
fn nearest_on([a, b, c]: [Vec3; 3], point: Vec3) -> Vec3 {
    let normal = (b - a).cross(c - a);
    let edges = [(a, b), (b, c), (c, a)];
    if normal != Vec3::ZERO
        && edges.iter().all(|&(from, to)| normal.cross(to - from).dot(point - from) >= 0.0)
    {
        return point - (point - a).project_onto(normal);
    }
    let on_edge = |(from, to): (Vec3, Vec3)| {
        let along = to - from;
        from + along
            * ((point - from).dot(along) / along.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0)
    };
    let [first, second, third] = edges.map(on_edge);
    let closer = |a: Vec3, b: Vec3| {
        if a.distance_squared(point) <= b.distance_squared(point) { a } else { b }
    };
    closer(closer(first, second), third)
}

/// Finds out what hangs together: for each of `count` things, the first one that it is linked with, directly or through
/// others.
pub fn connected(count: usize, links: impl IntoIterator<Item = [u32; 2]>) -> Vec<u32> {
    let root = |parent: &mut [u32], mut i: u32| {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    };
    let mut parent: Vec<u32> = (0..count as u32).collect();
    for link in links {
        let [a, b] = link.map(|i| root(&mut parent, i));
        parent[a.max(b) as usize] = a.min(b);
    }
    (0..count as u32).map(|i| root(&mut parent, i)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Box from the origin to `size`.
    fn cuboid(size: Vec3) -> Mesh {
        let positions = (0..8)
            .map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) * size)
            .collect();
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let triangles = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
        Mesh::new(positions, triangles)
    }

    #[test]
    fn measures_a_box() {
        let mesh = cuboid(Vec3::new(2.0, 3.0, 4.0));
        assert!((mesh.area() - 52.0).abs() < 1e-6);
        let (volume, center) = mesh.volume_and_center();
        assert!((volume - 24.0).abs() < 1e-6);
        assert!((center - DVec3::new(1.0, 1.5, 2.0)).length() < 1e-6);
        assert!(mesh.surface().is_closed());
        assert_eq!(mesh.bounds().unwrap().size(), Vec3::new(2.0, 3.0, 4.0));
    }

    #[test]
    fn counts_open_and_flipped_edges() {
        let mut mesh = cuboid(Vec3::ONE);
        mesh.triangles[0].swap(0, 1);
        assert_eq!(mesh.surface(), Surface { flipped_edges: 3, ..Surface::default() });
        mesh.triangles.remove(0);
        assert_eq!(mesh.surface(), Surface { open_edges: 3, ..Surface::default() });
    }

    #[test]
    fn mirroring_keeps_the_outside_outside() {
        let mut mesh = cuboid(Vec3::ONE);
        mesh.transform(Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        assert!((mesh.volume() - 1.0).abs() < 1e-6);
        mesh.invert();
        assert!((mesh.volume() + 1.0).abs() < 1e-6);
    }

    #[test]
    fn finds_the_nearest_place_on_the_surface() {
        let mesh = cuboid(Vec3::new(2.0, 3.0, 4.0));
        for (point, nearest) in [
            // In front of a side, inside, beyond an edge and beyond a corner.
            (Vec3::new(5.0, 1.0, 2.5), Vec3::new(2.0, 1.0, 2.5)),
            (Vec3::new(1.0, 1.5, 3.5), Vec3::new(1.0, 1.5, 4.0)),
            (Vec3::new(-1.0, -1.0, 1.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(3.0, 4.0, 9.0), Vec3::new(2.0, 3.0, 4.0)),
        ] {
            let found = mesh.nearest(point).unwrap();
            assert!(found.distance(nearest) < 1e-5, "{point}: {found}");
        }
        assert_eq!(Mesh::default().nearest(Vec3::ZERO), None);
        let side = mesh.triangles[mesh.nearest_triangle(Vec3::new(5.0, 1.0, 2.5)).unwrap()];
        assert!(mesh.corners(side).iter().all(|corner| corner.x == 2.0));
    }

    #[test]
    fn separates_bodies_and_joins_points() {
        let mut two = cuboid(Vec3::ONE);
        let mut second = cuboid(Vec3::ONE);
        second.transform(Affine3A::from_translation(Vec3::X * 5.0));
        two.append(&second);
        let bodies = two.bodies();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[1].bounds().unwrap().min.x, 5.0);

        let soup = Mesh::new(
            two.triangles.iter().flat_map(|&t| two.corners(t)).collect(),
            (0..two.triangles.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
        );
        assert_eq!(soup.body_labels().1, 24);
        let mut welded = soup;
        welded.weld();
        assert_eq!((welded.positions.len(), welded.body_labels().1), (16, 2));
        assert!(welded.surface().is_closed());
    }

    #[test]
    fn colours_stay_only_if_every_point_has_one() {
        let plain = cuboid(Vec3::ONE);
        let red = Mesh { colors: vec![[255, 0, 0]; 8], ..plain.clone() };
        let colors = |parts: &[&Mesh]| {
            let mut all = Mesh::default();
            parts.iter().for_each(|part| all.append(part));
            all.colors.len()
        };
        assert_eq!([colors(&[&red, &Mesh::default(), &red]), colors(&[&red, &plain])], [16, 0]);
    }
}
