use std::sync::Arc;

use miniaturist_figure::Piece;
use miniaturist_geometry::{
    Mesh,
    glam::Vec3,
    picture::Paint,
    srgb::{from_srgb, to_srgb},
};
use rayon::prelude::*;

use crate::{Cloud, Colour, Fine, Spotted, cloud::lights, print::dot};

/// Over so many mm, the edge of a dot goes into the colours around it.
const EDGE: f32 = 0.3;

/// Colours with so many times as much light.
pub fn brighter(colors: &[[u8; 3]], times: f32) -> Vec<[u8; 3]> {
    colors.par_iter().map(|&color| to_srgb((from_srgb(color) * times).min(Vec3::ONE))).collect()
}

/// A finished figure in all colours of its raw model or photo, on a base with a name in one colour each.
#[derive(Clone, Debug)]
pub struct Full {
    fine: Arc<Fine>,
    /// One sRGB colour for each point of the fine surface.
    colors: Vec<[u8; 3]>,
}

impl Full {
    /// `figure` holds the colours that [`crate::carry`] has brought, one for each point of the fine surface. The dots come over
    /// them. Those without a size are left out: a whole marking in one colour would lose all of its fur.
    pub fn new(
        fine: Arc<Fine>,
        figure: &[[u8; 3]],
        [base, name]: [Colour; 2],
        dots: &[(Spotted, Colour)],
    ) -> Self {
        let color = |(&piece, &figure): (&Piece, &[u8; 3])| match piece {
            Piece::Figure => figure,
            Piece::Base => base.0,
            Piece::Name => name.0,
        };
        let mut colors: Vec<_> = fine.pieces.iter().zip(figure).map(color).collect();
        let dots =
            dots.iter().filter_map(|(place, colour)| Some((fine.nearest(place.at)?, place.size_mm?, colour)));
        let dots: Vec<_> = dots.collect();
        if !dots.is_empty() {
            let net = fine.net();
            for (middle, size, colour) in dots {
                for (point, share) in dot(&net, &fine.mesh.positions, middle, size / 2.0, EDGE) {
                    let [below, own] = [colors[point], colour.0].map(from_srgb);
                    colors[point] = to_srgb(below.lerp(own, share));
                }
            }
        }
        Self { fine, colors }
    }

    /// The surface to which the colours belong.
    pub fn mesh(&self) -> &Mesh {
        &self.fine.mesh
    }

    /// One sRGB colour for each point of the surface.
    pub fn colors(&self) -> &[[u8; 3]] {
        &self.colors
    }

    /// The colours of the figure without base and name, to ask for them at any place on it.
    pub fn cloud(&self) -> Cloud {
        let points = self.fine.mesh.positions.iter().zip(&self.colors).zip(&self.fine.pieces);
        let figure = points.filter(|(_, piece)| **piece == Piece::Figure).map(|(point, _)| point);
        let (places, colors): (Vec<_>, Vec<_>) = figure.unzip();
        Cloud::new(&places, lights(&colors))
    }

    /// For pictures of [`Self::mesh`].
    pub fn paint(&self) -> Paint<'_> {
        Paint::Points(&self.colors)
    }
}
