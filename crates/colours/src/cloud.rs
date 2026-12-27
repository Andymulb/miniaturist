use std::num::NonZero;

use kiddo::{ImmutableKdTree, SquaredEuclidean};
use miniaturist_geometry::{
    glam::Vec3,
    srgb::{from_srgb, to_srgb},
};

/// Points with a colour each, to ask for the colour at any place near them.
#[derive(Debug)]
pub struct Cloud {
    /// None without points.
    tree: Option<ImmutableKdTree<f32, 3>>,
    /// Amounts of light.
    lights: Vec<Vec3>,
}

impl Cloud {
    /// `lights` holds the amounts of light of each point.
    pub(crate) fn new(points: &[Vec3], lights: Vec<Vec3>) -> Self {
        let points: Vec<[f32; 3]> = points.iter().map(|point| point.to_array()).collect();
        Self { tree: ImmutableKdTree::new_from_slice(&points).ok(), lights }
    }

    /// The colour at a place in sRGB. White if there are no points.
    pub fn color(&self, place: Vec3) -> [u8; 3] {
        to_srgb(self.at(place, const { NonZero::new(4).unwrap() }))
    }

    /// Amounts of light at a place: the mean of the nearest points, where the nearer ones count more.
    pub(crate) fn at(&self, place: Vec3, count: NonZero<usize>) -> Vec3 {
        let Some(tree) = &self.tree else { return Vec3::ONE };
        let near = tree.query(&place.to_array()).nearest_n::<SquaredEuclidean<f32>>(count).execute();
        let first = near.iter().map(|it| it.distance).fold(f32::INFINITY, f32::min).sqrt();
        let (mut light, mut all) = (Vec3::ZERO, 0.0);
        for it in &near {
            // Far from all of them, no single one should stand out.
            let weight = 1.0 / (it.distance.sqrt() + 0.03 + 0.2 * first);
            light += self.lights[it.item as usize] * weight;
            all += weight;
        }
        if all > 0.0 { light / all } else { Vec3::ONE }
    }
}

/// The amounts of light of some colours.
pub(crate) fn lights(colors: &[[u8; 3]]) -> Vec<Vec3> {
    colors.iter().map(|&color| from_srgb(color)).collect()
}
