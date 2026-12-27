//! The figure and coarse copies of it.

use std::{borrow::Cow, collections::HashMap};

use glam::{DVec3, Vec3};
use miniaturist_geometry::{Bounds, Mesh};

/// The figure and its size.
pub struct Figure<'a> {
    pub mesh: Cow<'a, Mesh>,
    /// Middle of the box around it.
    pub middle: DVec3,
    /// Distance from the middle to the farthest point in mm.
    pub reach: f64,
    /// Its longest side in mm. Models and cut-outs resolve a certain share of it.
    pub length: f64,
}

impl<'a> Figure<'a> {
    /// `None` if there is no surface.
    pub fn new(mesh: &'a Mesh) -> Option<Self> {
        let corners: Vec<Vec3> = mesh.triangles.iter().flat_map(|&t| mesh.corners(t)).collect();
        let bounds = Bounds::of(&corners)?;
        let middle = bounds.center();
        let reach = corners.iter().map(|p| p.distance_squared(middle)).fold(0.0, f32::max).sqrt();
        (reach > 0.0 && reach.is_finite()).then_some(Self {
            mesh: Cow::Borrowed(mesh),
            middle: middle.as_dvec3(),
            reach: reach.into(),
            length: bounds.size().max_element().into(),
        })
    }

    /// The same figure with fewer triangles, for small pictures: all points within a cube become one. `fineness` is the
    /// number of cubes from the middle to the farthest point.
    pub fn coarser(&self, fineness: f64) -> Figure<'static> {
        let cell = (self.reach / fineness) as f32;
        let middle = self.middle.as_vec3();
        let mut numbers = HashMap::new();
        let mut sums: Vec<(Vec3, f32)> = Vec::new();
        let new_number: Vec<u32> = (self.mesh.positions.iter())
            .map(|&p| {
                let offset = p - middle;
                let number = *numbers.entry((offset / cell).floor().as_ivec3()).or_insert_with(|| {
                    sums.push((Vec3::ZERO, 0.0));
                    sums.len() as u32 - 1
                });
                let sum = &mut sums[number as usize];
                *sum = (sum.0 + offset, sum.1 + 1.0);
                number
            })
            .collect();
        let positions = sums.into_iter().map(|(sum, count)| middle + sum / count).collect();
        let triangles = (self.mesh.triangles.iter())
            .map(|t| t.map(|i| new_number[i as usize]))
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect();
        Figure { mesh: Cow::Owned(Mesh::new(positions, triangles)), ..*self }
    }
}
