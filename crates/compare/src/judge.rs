//! Decides what a photo says about the figure.

use glam::{DVec3, DVec4};

use crate::{
    Difference, Kind, PhotoResult, Verdict,
    figure::Figure,
    fit::{Fit, Sight},
    look::{DOUBT, Look},
    measure::{Gap, frame, gaps, shown},
};

/// Even a good figure is off by about this share of its length somewhere.
const GOOD: f64 = 1.0 / 75.0;
/// Four of five places on the outline are closer than the usual distance. If they scatter at random, only one in several
/// hundred is farther away than this many times as much.
const SCATTER: f64 = 2.5;
/// A cut-out takes along up to 0.9 mm of the surroundings of a figure 70 mm high, but it loses up to 1.9 mm of pale fur
/// and thin tips. So it takes this share of the figure's length more to say that it has something extra.
const LOST: f64 = 0.005;
/// Closer places aren't looked at: about half of what a good figure is off anyway.
const TINY: f64 = 0.007;
/// Two differences that are closer than this share of the figure's length are about the same part, such as an ear.
const SAME_PART: f32 = 0.12;
/// With a larger error than this share of the figure's length, a whole ear could be missing, and nothing would be said.
const USELESS: f64 = 0.04;
/// A figure matches, or matches apart from one large piece, only if everything else is closer than this share of its
/// length. In tests, all rougher matches were wrong: a mirrored figure, another subject, or a camera on the wrong side.
const CLOSE: f64 = 0.03;
/// Where the photo shows less of the figure than this share of the box around it, as in a portrait, many places for the
/// camera fit, more than were tried. Without this rule, one in eight animals that the border of the photo cuts off would
/// match wrongly.
const ENOUGH: f64 = 0.6;
/// Another place for the camera counts if it costs at most this many times as much as the best one. For photos that fit,
/// that makes it about half as likely.
const AS_GOOD: f64 = 1.15;
/// Where a tip is missing, the cut-out often lacks a part of it too. So a fault can be larger than it looks: in tests,
/// most of those that weren't noticed were less than a third larger than the error.
const UNSEEN: f64 = 1.35;
/// Two photos show the depth if their lines of sight are at least this many degrees apart.
const ACROSS: f64 = 50.0;

/// What a photo says, and from where it may have been taken.
pub struct Judgement {
    pub result: PhotoResult,
    /// Directions from the figure to all places for the camera that explain the photo about equally well.
    from: Vec<DVec3>,
}

/// What the photo says if it was taken from a certain place.
struct Answer {
    /// Differences up to this many mm can't be told from noise.
    error: f64,
    /// The larger ones, first those that are sure.
    differences: Vec<Difference>,
}

impl Answer {
    fn new(figure: &Figure, look: &Look, fit: &Fit) -> Self {
        let (low, high) = frame(figure, &fit.pose.lens(figure.middle));
        let Some(wide) = look.with_room_for(low.as_vec2(), high.as_vec2()) else {
            return Self { error: figure.length, differences: Vec::new() };
        };
        let pose = fit.pose.shifted(((look.origin - wide.origin) * look.scale).as_dvec2());
        let look = &*wide;
        let sight = Sight::new(figure, &pose.lens(figure.middle), look);
        // If much of the outline is off, the camera isn't known exactly either. And no outline is more exact than a pixel
        // of the photo.
        let pixel = f64::from(look.scale) / pose.scale;
        // If the line of sight doesn't meet the middle of the photo, either the photo was cropped, or the figure is
        // stretched. The outline can't tell. The ends of the figure are half its length away from its middle.
        let middle = (look.photo.0 + look.photo.1).as_dvec2() / 2.0;
        let stretched = pose.stretch(middle) * figure.length / 2.0;
        let noise_in = |look: &Look| {
            let usual = sight.usual_distance(look) / pose.scale;
            DVec4::new(GOOD * figure.length, SCATTER * usual, pixel, stretched).length()
        };
        let gaps = |level: f32| gaps(figure, &pose, &sight, look, TINY * figure.length, level);
        let all = gaps(0.5);
        let mut noise = noise_in(look);
        // A whole handle can be more than a fifth of the outline. That says nothing about the rest.
        if noise > USELESS * figure.length
            && let Some(largest) = all.first()
        {
            let rest = noise_in(&look.without(&largest.pixels));
            if rest < CLOSE * figure.length {
                noise = rest;
            }
        }
        let lost = LOST * figure.length + pixel;
        let is_large = |gap: &Gap| gap.size > noise + if gap.kind == Kind::Extra { lost } else { 0.0 };
        let (large, small): (Vec<_>, Vec<_>) = all.into_iter().partition(is_large);
        // The error covers everything that isn't reported. It stays finite even if nothing fits.
        let error = small.iter().map(|gap| gap.size).fold(noise, f64::max).min(figure.length);
        // What only some of the looks at the photo have shown may be a mistake of the cut-out.
        let (sure, unsure): (Vec<_>, Vec<_>) = large.into_iter().partition(|gap| gap.doubt < noise);
        // It is more often a pale or thin part that the other looks have lost. So if the figure lacks it, one look is
        // enough to mention it.
        let faint = gaps(DOUBT).into_iter().filter(|gap| gap.kind == Kind::Missing && is_large(gap));
        let difference = |gap: Gap, is_sure| Difference {
            kind: gap.kind,
            size: gap.size as f32,
            in_photo: gap.middle / look.scale + look.origin,
            on_figure: gap.on_figure.as_vec3(),
            is_sure,
        };
        let mut differences: Vec<_> = sure.into_iter().map(|gap| difference(gap, true)).collect();
        for gap in faint.chain(unsure) {
            let unsure = difference(gap, false);
            if !differences.iter().any(|known| is_same(known, &unsure, figure)) {
                differences.push(unsure);
            }
        }
        differences.retain(|difference| f64::from(difference.size) > error);
        Self { error, differences }
    }

    fn sure(&self) -> impl Iterator<Item = &Difference> {
        self.differences.iter().filter(|difference| difference.is_sure)
    }

    /// True if another answer is sure about the same places.
    fn agrees_with(&self, other: &Self, figure: &Figure) -> bool {
        let names = |answer: &Self, a: &Difference| answer.sure().any(|b| is_same(a, b, figure));
        self.sure().all(|d| names(other, d)) && other.sure().all(|d| names(self, d))
    }
}

fn is_same(a: &Difference, b: &Difference, figure: &Figure) -> bool {
    a.kind == b.kind && a.on_figure.distance(b.on_figure) < SAME_PART * figure.length as f32
}

/// The answer for the best pose. `None` if there is no pose.
pub fn judge(figure: &Figure, look: &Look, fits: &[Fit]) -> Option<Judgement> {
    let cheapest = fits.first()?;
    let shows_enough = shown(frame(figure, &cheapest.pose.lens(figure.middle)), look) > ENOUGH;
    // Other places for the camera may explain the photo about as well. But where nearly everything is off, a place
    // explains nothing, even if it is the cheapest.
    let is_useful = |answer: &Answer| answer.error <= USELESS * figure.length;
    let (useful, useless): (Vec<_>, Vec<_>) = (fits.iter())
        .filter(|fit| fit.cost <= AS_GOOD * cheapest.cost)
        .map(|fit| (fit.pose, Answer::new(figure, look, fit)))
        .partition(|(_, answer)| is_useful(answer));
    let explains = shows_enough && !useful.is_empty();
    let mut answers = if useful.is_empty() { useless } else { useful };
    let from = answers.iter().map(|(pose, _)| pose.towards_camera()).collect();
    let (pose, mut answer) = answers.remove(0);
    let verdict = if !explains {
        Verdict::NoFit
    } else if answers.iter().any(|(_, rival)| !answer.agrees_with(rival, figure)) {
        Verdict::SeveralPlaces
    } else if answer.sure().next().is_some() {
        Verdict::Differs
    } else if answer.error > CLOSE * figure.length {
        Verdict::NoFit
    } else {
        Verdict::Matches
    };
    if verdict == Verdict::Matches {
        answer.error *= UNSEEN;
    }
    answer.differences.retain(|difference| verdict.is_clear() && f64::from(difference.size) > answer.error);
    let pose = pose.enlarged(1.0 / f64::from(look.scale)).shifted(look.origin.as_dvec2());
    let result = PhotoResult {
        verdict,
        camera: pose.lens(figure.middle).camera(),
        differences: answer.differences,
        error: answer.error as f32,
    };
    Some(Judgement { result, from })
}

/// True if two photos match that were surely taken from clearly different sides. Two opposite sides show the same
/// outline, only mirrored.
pub fn shows_depth(photos: &[Judgement]) -> bool {
    let limit = ACROSS.to_radians().cos();
    let matching: Vec<_> = photos.iter().filter(|photo| photo.result.verdict == Verdict::Matches).collect();
    let is_across =
        |a: &Judgement, b: &Judgement| a.from.iter().all(|a| b.from.iter().all(|b| a.dot(*b).abs() < limit));
    (matching.iter().enumerate()).any(|(i, a)| matching[..i].iter().any(|b| is_across(a, b)))
}
