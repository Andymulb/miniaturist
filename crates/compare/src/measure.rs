//! Measures where two outlines differ.

use glam::{DVec2, DVec3, Vec2};

use crate::{
    Kind,
    figure::Figure,
    fit::Sight,
    look::{DOUBT, Look},
    outline::Outline,
    pose::{Lens, Pose},
    regions::regions,
};

/// A connected place that only one of the two covers.
#[derive(Clone, Debug)]
pub struct Gap {
    pub kind: Kind,
    /// Largest distance from there to the other one, in mm on the figure.
    pub size: f64,
    /// So much smaller it would be if only places counted where the cut-out is sure.
    pub doubt: f64,
    /// Middle of the place in pixels.
    pub middle: Vec2,
    /// The nearest place on the figure.
    pub on_figure: DVec3,
    /// The pixels of this place.
    pub pixels: Vec<usize>,
}

/// A pixel that only one of the two covers.
struct Lone {
    /// Distance to the other one in mm.
    size: f64,
    /// The same as far as the cut-out is sure.
    sure: f64,
    /// The nearest place on the figure's outline.
    rim: usize,
}

/// All places where the two are more than `least` mm apart, the largest first. The subject covers a pixel if its share
/// is at least `level`.
pub fn gaps(figure: &Figure, pose: &Pose, sight: &Sight, look: &Look, least: f64, level: f32) -> Vec<Gap> {
    let lens = pose.lens(figure.middle);
    let width = look.outline.size.width as usize;
    let middle_of = |i: usize| Vec2::new((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
    // The line around everything that may belong to the subject.
    let widest: Vec<f32> = look.cover.iter().map(|share| share + 0.5 - DOUBT).collect();
    let widest = Outline::of(&widest, look.outline.size);
    let lone = |i: usize| {
        let (share, extra) = (look.cover[i], sight.cover[i] >= 0.5);
        if share.is_nan() || extra == (share >= level) {
            return None;
        }
        let at = middle_of(i);
        let rim = sight.outline.nearest(at)?;
        let (size, sure) = if extra {
            // Beyond the border of the photo the subject may go on.
            let border = look.to_border(at);
            let sure = to(&widest, at).filter(|_| share <= DOUBT).unwrap_or(0.0);
            (to(&look.outline, at)?.min(border), sure.min(border))
        } else {
            let far = to(&sight.outline, at)?;
            (far, if share >= 1.0 - DOUBT { far } else { 0.0 })
        };
        let mm = lens.depth(sight.places[rim]) / lens.focal;
        let [size, sure] = [size, sure].map(|pixels| f64::from(pixels) * mm);
        (size >= least).then_some(Lone { size, sure, rim })
    };
    let lone: Vec<Option<Lone>> = (0..look.cover.len()).map(lone).collect();

    let kind_of = |i: usize| if sight.cover[i] >= 0.5 { Kind::Extra } else { Kind::Missing };
    let kinds: Vec<_> = lone.iter().enumerate().map(|(i, lone)| lone.as_ref().map(|_| kind_of(i))).collect();
    let gap = |region: Vec<usize>| {
        let pixels = || region.iter().filter_map(|&i| lone[i].as_ref());
        let farthest = pixels().max_by(|a, b| a.size.total_cmp(&b.size))?;
        Some(Gap {
            kind: kind_of(region[0]),
            size: farthest.size,
            doubt: farthest.size - pixels().map(|lone| lone.sure).fold(0.0, f64::max),
            middle: region.iter().map(|&i| middle_of(i)).sum::<Vec2>() / region.len() as f32,
            on_figure: sight.places[farthest.rim],
            pixels: region,
        })
    };
    let mut gaps: Vec<Gap> = regions(width, &kinds).into_iter().filter_map(gap).collect();
    gaps.sort_by(|a, b| b.size.total_cmp(&a.size));
    gaps
}

/// Distance to the nearest place on an outline.
fn to(outline: &Outline, at: Vec2) -> Option<f32> {
    Some(at.distance(outline.rims[outline.nearest(at)?].at))
}

/// Corners of the box around the figure in the picture.
pub fn frame(figure: &Figure, lens: &Lens) -> (DVec2, DVec2) {
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for corner in figure.mesh.triangles.iter().flat_map(|&triangle| figure.mesh.corners(triangle)) {
        let at = lens.project(corner.as_dvec3());
        (low, high) = (low.min(at), high.max(at));
    }
    (low, high)
}

/// Share of a box that lies inside of the photo.
pub fn shown((low, high): (DVec2, DVec2), look: &Look) -> f64 {
    let inside = high.min(look.photo.1.as_dvec2()) - low.max(look.photo.0.as_dvec2());
    inside.max(DVec2::ZERO).element_product() / (high - low).element_product()
}
