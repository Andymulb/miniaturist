use std::num::NonZero;

use miniaturist_figure::{Piece, Stand};
use miniaturist_geometry::{Mesh, glam::Vec3, srgb::to_srgb};
use rayon::prelude::*;

use crate::{
    Fine,
    cloud::{Cloud, lights},
    fine::{refine, scale},
};

/// So many points of the raw model make the colour of one on the figure.
const NEAR: NonZero<usize> = NonZero::new(12).unwrap();
/// The raw model needs a point at least this often, in mm. Those of the AI model have far more, simple ones from a file don't.
const RAW_LONGEST: f32 = 0.5;

/// Carries the colours of a raw model over to the figure that was made from it: one for each point of `fine`. `colors` holds
/// one for each point of the raw model. Where a hole was closed, the nearest colours count. Points of base and name stay white,
/// and so does everything without colours.
pub fn carry(fine: &Fine, raw: &Mesh, colors: &[[u8; 3]], stand: &Stand) -> Vec<[u8; 3]> {
    if colors.len() != raw.positions.len() || colors.is_empty() {
        return vec![[255; 3]; fine.pieces.len()];
    }
    let raw = as_subject(raw, colors, stand);
    let at = |(&place, &piece): (&Vec3, &Piece)| match piece {
        Piece::Figure => to_srgb(raw.at(stand.on_subject(place), NEAR).clamp(Vec3::ZERO, Vec3::ONE)),
        _ => [255; 3],
    };
    fine.mesh.positions.par_iter().zip(&fine.pieces).map(at).collect()
}

/// The colours of a mesh for other points: those of the same shape, or of nearly the same. Another kind of Mac makes a 3D model
/// again with its points in slightly other places.
pub fn onto(points: &[Vec3], coloured: &Mesh) -> Vec<[u8; 3]> {
    if *points == coloured.positions && points.len() == coloured.colors.len() {
        return coloured.colors.clone();
    }
    let cloud = Cloud::new(&coloured.positions, lights(&coloured.colors));
    points.par_iter().map(|&point| to_srgb(cloud.at(point, NonZero::<usize>::MIN))).collect()
}

/// The raw model in mm, as the subject of the figure lies.
fn as_subject(raw: &Mesh, colors: &[[u8; 3]], stand: &Stand) -> Cloud {
    let place = |&place: &Vec3| stand.from_model.transform_point3(place) * stand.height_mm;
    let mut mesh = Mesh::new(raw.positions.par_iter().map(place).collect(), raw.triangles.clone());
    let mut lights = lights(colors);
    let mut labels = vec![(); mesh.triangles.len()];
    for [a, b] in refine(&mut mesh, &mut labels, |()| true, RAW_LONGEST * scale(stand.height_mm)) {
        lights.push(lights[a as usize].midpoint(lights[b as usize]));
    }
    Cloud::new(&mesh.positions, lights)
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{glam::vec3, srgb::from_srgb};

    use super::*;
    use crate::shapes::{Figured, figured};

    const RED: [u8; 3] = [200, 40, 30];
    const BLUE: [u8; 3] = [30, 60, 190];

    fn off(one: [u8; 3], other: [u8; 3]) -> u8 {
        (0..3).map(|k| one[k].abs_diff(other[k])).max().unwrap()
    }

    #[test]
    fn a_marking_lies_where_the_model_has_it() {
        // Turned, tipped upright and larger: the way back has to find the same place.
        let Figured { raw, figure } = figured(|at| if at.y < 0.0 { RED } else { BLUE });
        let fine = Fine::new(&figure.finished, &figure.pieces, figure.stand.height_mm);
        let colours = carry(&fine, &raw, &raw.colors, &figure.stand);
        let mut counted = 0;
        for ((&place, &piece), &colour) in fine.mesh.positions.iter().zip(&fine.pieces).zip(&colours) {
            let in_model = figure.stand.place_in_model(figure.stand.spot(place));
            if piece != Piece::Figure || in_model.y.abs() < 1.5 {
                continue;
            }
            counted += 1;
            assert!(off(colour, if in_model.y < 0.0 { RED } else { BLUE }) <= 1, "{colour:?} at {in_model}");
        }
        assert!(counted > 10_000, "{counted}");
        assert_eq!(colours, carry(&fine, &raw, &raw.colors, &figure.stand));
    }

    #[test]
    fn points_in_other_places_take_the_nearest_colour() {
        let raw = figured(|at| if at.y < 0.0 { RED } else { BLUE }).raw;
        assert_eq!(onto(&raw.positions, &raw), raw.colors);
        // Another number of points, in another order, each a little off.
        let points = || raw.positions.iter().zip(&raw.colors).rev().step_by(3);
        let moved: Vec<Vec3> = points().map(|(at, _)| at + vec3(0.001, -0.002, 0.001)).collect();
        assert_eq!(onto(&moved, &raw), points().map(|(_, &colour)| colour).collect::<Vec<_>>());
    }

    #[test]
    fn a_closed_hole_gets_the_nearest_colours() {
        let Figured { mut raw, figure } = figured(|_| RED);
        // Without the top of the body, everything there is far from the model.
        let top = raw.bounds().unwrap().max.z;
        let is_kept = |triangle: &[u32; 3]| raw.corners(*triangle).iter().any(|at| at.z < top - 1e-3);
        let kept = raw.triangles.iter().filter(|triangle| is_kept(triangle)).copied().collect();
        raw = raw.with_triangles(kept);
        let fine = Fine::new(&figure.finished, &figure.pieces, figure.stand.height_mm);
        let colours = carry(&fine, &raw, &raw.colors, &figure.stand);
        for (&piece, &colour) in fine.pieces.iter().zip(&colours) {
            let expected = if piece == Piece::Figure { RED } else { [255; 3] };
            assert!(off(colour, expected) <= 1, "{colour:?}");
        }
    }

    #[test]
    fn a_model_without_colours_gives_none() {
        let Figured { raw, figure } = figured(|_| RED);
        let fine = Fine::new(&figure.finished, &figure.pieces, 70.0);
        assert!(carry(&fine, &raw, &[], &figure.stand).iter().all(|&colour| colour == [255; 3]));
    }

    #[test]
    fn colours_mix_as_light() {
        let cloud = Cloud::new(&[Vec3::ZERO, Vec3::X], lights(&[[0; 3], [255; 3]]));
        let [grey, ..] = cloud.color(vec3(0.5, 0.0, 0.0));
        assert!((from_srgb([grey; 3]).x - 0.5).abs() < 0.01, "{grey}");
    }
}
