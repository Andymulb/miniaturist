//! Moves the camera until the figure's outline lies on the photo's outline.

use glam::{DVec2, DVec3, Vec2};
use miniaturist_geometry::picture::draw;

use crate::{
    PhotoOutline,
    equations::Equations,
    figure::Figure,
    look::Look,
    outline::{Outline, Rim},
    pose::{Lens, Pose, VALUES},
};

/// What is known about the camera before looking at the outline, in pixels of the picture it is used with.
#[derive(Clone, Copy, Debug)]
pub struct Hints {
    /// Focal length according to the photo's file.
    pub focal: Option<f64>,
    /// Middle of the photo.
    pub center: DVec2,
    /// Longer side of the photo.
    pub side: f64,
}

/// Number of things that make a pose unlikely by itself.
const HINTS: usize = 9;
/// So many of them, the first ones, come from the photo's file. If the photo was cropped, all of them are wrong at once.
const FROM_FILE: usize = 3;

impl Hints {
    pub fn new(photo: &PhotoOutline, look: &Look) -> Self {
        let size = DVec2::new(photo.mask.width().into(), photo.mask.height().into());
        let scale = f64::from(look.scale);
        Self {
            // There are no other lenses. The value compares the diagonal of the photo with that of the film, 43.27 mm.
            focal: (photo.focal_35mm.filter(|mm| (4.0..4000.0).contains(mm)))
                .map(|mm| f64::from(mm) / 43.27 * size.length() * scale),
            center: (size / 2.0 - look.origin.as_dvec2()) * scale,
            side: size.max_element() * scale,
        }
    }

    pub fn enlarged(&self, by: f64) -> Self {
        Self { focal: self.focal.map(|f| f * by), center: self.center * by, side: self.side * by }
    }

    /// How far a pose is from the usual, each value in units of its usual scatter.
    fn surprise(&self, pose: &Pose, reach: f64) -> [f64; HINTS] {
        let off_middle = (pose.center - self.center) / self.side;
        // What the file says is right to a few percent: makers round, and some compare the longer sides. Then the
        // line of sight also meets the middle of the photo. Both are wrong if the photo was cropped.
        let [focal, x, y] = self.focal.map_or([0.0; 3], |focal| {
            [(pose.focal() / focal).ln() / 0.05, off_middle.x / 0.02, off_middle.y / 0.02]
        });
        // Most photos are taken from 3 to 12 times the size of the subject.
        let distance = (pose.nearness * reach * 7.0).ln() / 0.7;
        // Most are taken nearly upright and from above the ground.
        let up = pose.turn * DVec3::Z;
        let below = pose.towards_camera().z.min(0.0);
        [
            focal,
            x,
            y,
            distance,
            off_middle.x / 0.4,
            off_middle.y / 0.4,
            up.x / 0.2,
            up.y.min(0.0) / 0.2,
            below / 0.2,
        ]
    }
}

/// A circle in the picture.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub middle: Vec2,
    pub radius: f32,
}

/// A pose and how badly it explains the photo. A difference of 1 between two costs means that one pose is about e times
/// as likely as the other, if the scatter is right.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub cost: f64,
    pub pose: Pose,
    /// The part of the outlines that was left out.
    pub without: Option<Part>,
}

/// The figure as seen from one pose.
pub struct Sight {
    pub outline: Outline,
    /// The places on the figure that belong to the places on its outline.
    pub places: Vec<DVec3>,
    /// Share of each pixel that the figure covers: 0 or 1.
    pub cover: Vec<f32>,
}

impl Sight {
    pub fn new(figure: &Figure, lens: &Lens, look: &Look) -> Self {
        let drawing = draw(&figure.mesh, &lens.camera(), look.outline.size);
        let cover: Vec<f32> = drawing.depth.iter().map(|d| f32::from(d.is_finite())).collect();
        let outline = Outline::of(&cover, drawing.size);
        let places =
            outline.rims.iter().map(|rim| lens.place(rim.at, drawing.depth[rim.pixel as usize])).collect();
        Self { outline, places, cover }
    }

    /// The distance in pixels that four of five places on the two outlines stay below.
    pub fn usual_distance(&self, look: &Look) -> f64 {
        let mut far: Vec<f32> = Vec::new();
        for (from, to) in [(&self.outline, &look.outline), (&look.outline, &self.outline)] {
            let seen = from.rims.iter().filter(|rim| look.shows(rim));
            far.extend(seen.filter_map(|rim| Some(rim.at.distance(to.rims[to.nearest(rim.at)?].at))));
        }
        far.sort_by(f32::total_cmp);
        far.get(far.len() * 4 / 5).map_or(f64::INFINITY, |&far| far.into())
    }
}

/// A place on the figure that should lie on the photo's outline.
struct Pull {
    place: DVec3,
    /// Direction across the figure's outline there.
    out: Vec2,
    /// The place on the photo's outline, or `None` if the nearest one counts.
    target: Option<usize>,
    /// Share in the whole cost.
    share: f64,
}

/// Fits poses to one photo.
#[derive(Clone, Copy)]
pub struct Fitter<'a> {
    pub figure: &'a Figure<'a>,
    pub look: &'a Look,
    pub hints: Hints,
    /// Uses every n-th place on the outlines.
    pub every: usize,
    /// Usual distance between the outlines in pixels.
    pub scatter: f64,
    /// Leaves out this part of the outlines.
    pub without: Option<Part>,
}

impl Fitter<'_> {
    /// Improves a pose until two rounds in a row gain hardly anything, and returns the best one seen.
    pub fn improve(&self, start: &Pose, most_rounds: usize) -> Fit {
        let mut best = Fit { cost: f64::INFINITY, pose: *start, without: self.without };
        let (mut pose, mut idle) = (*start, 0);
        for _ in 0..most_rounds {
            let (cost, next) = self.step(&pose);
            idle = if cost < best.cost - 0.1 { 0 } else { idle + 1 };
            if cost < best.cost {
                best = Fit { cost, pose, ..best };
            }
            if idle == 2 {
                break;
            }
            pose = next;
        }
        best
    }

    /// The figure as seen from a pose.
    pub fn sight(&self, pose: &Pose) -> Sight {
        Sight::new(self.figure, &pose.lens(self.figure.middle), self.look)
    }

    /// Cost of a pose, and a better pose.
    pub fn step(&self, pose: &Pose) -> (f64, Pose) {
        let pulls = self.pulls(&self.sight(pose));
        // The second time costs nearly nothing, because the figure isn't drawn again.
        let (cost, equations) = self.equations(pose, &pulls);
        let next = self.solve(pose, &equations);
        (cost, self.solve(&next, &self.equations(&next, &pulls).1))
    }

    fn solve(&self, pose: &Pose, equations: &Equations<VALUES>) -> Pose {
        pose.moved(&equations.solve().map(|s| s.clamp(-10.0, 10.0)), self.figure.reach)
    }

    /// Pairs places on the figure's outline with the nearest ones on the photo's outline, and the other way round.
    fn pulls(&self, sight: &Sight) -> Vec<Pull> {
        let photo = &self.look.outline;
        let counts = |rim: &Rim| self.without.is_none_or(|part| rim.at.distance(part.middle) > part.radius);
        let own: Vec<_> = (sight.outline.rims.iter().zip(&sight.places))
            .step_by(self.every)
            .filter(|(rim, _)| self.look.shows(rim))
            .collect();
        let others: Vec<_> = photo.rims.iter().enumerate().step_by(self.every).collect();
        // Neighbouring places differ in the same way. About so many differ independently of each other:
        let freedom = f64::from(photo.rims.len() as f32 / (0.04 * self.look.side()));
        let share = |count: usize| freedom / 2.0 / count as f64;
        let (own_share, other_share) = (share(own.len()), share(others.len()));
        let there = own.iter().filter(|(rim, _)| counts(rim)).map(|&(rim, &place)| Pull {
            place,
            out: rim.out,
            target: None,
            share: own_share,
        });
        let back = others.iter().filter(|(_, rim)| counts(rim)).filter_map(|&(i, rim)| {
            let nearest = sight.outline.nearest_facing(rim.at, rim.out)?;
            let (place, out) = (sight.places[nearest], sight.outline.rims[nearest].out);
            Some(Pull { place, out, target: Some(i), share: other_share })
        });
        there.chain(back).collect()
    }

    /// Cost of a pose, and what the pulls and hints demand from it.
    fn equations(&self, pose: &Pose, pulls: &[Pull]) -> (f64, Equations<VALUES>) {
        let photo = &self.look.outline;
        let lens = pose.lens(self.figure.middle);
        let lenses = self.moved(pose);
        let mut cost = if pulls.is_empty() { f64::INFINITY } else { 0.0 };
        let mut equations = Equations::new(0.1);
        for pull in pulls {
            let at = lens.project(pull.place);
            let target = pull.target.or_else(|| photo.nearest_facing(at.as_vec2(), pull.out));
            let Some(rim) = target.map(|i| &photo.rims[i]) else { continue };
            let agree = f64::from(pull.out.dot(rim.out));
            if agree < 0.5 {
                cost += pull.share * WORST;
                continue;
            }
            let (apart, out) = (at - rim.at.as_dvec2(), rim.out.as_dvec2());
            let across = apart.dot(out);
            // Along the outline, the nearest place is known only to a pixel or two.
            let along = (apart.dot(out.perp()).abs() - 1.5).max(0.0);
            let (badness, weight) = robust(across.hypot(along) / self.scatter);
            cost += pull.share * badness;
            let weight = weight * agree * pull.share / self.scatter.powi(2);
            equations.add(across, &slope(&lens, &lenses, pull.place, out), weight);
        }
        let surprise = self.hints.surprise(pose, self.figure.reach);
        let slopes = moves(pose, self.figure.reach).map(|p| self.hints.surprise(&p, self.figure.reach));
        let (badness, file_weight) = robust(surprise[..FROM_FILE].iter().map(|s| s * s).sum::<f64>().sqrt());
        cost += badness;
        for (i, surprise) in surprise.into_iter().enumerate() {
            let (badness, weight) = if i < FROM_FILE { (0.0, file_weight) } else { robust(surprise) };
            cost += badness;
            equations.add(surprise, &slopes.map(|s| (s[i] - surprise) / STEP), weight);
        }
        (cost, equations)
    }

    fn moved(&self, pose: &Pose) -> [Lens; VALUES] {
        moves(pose, self.figure.reach).map(|pose| pose.lens(self.figure.middle))
    }
}

/// Step for slopes.
const STEP: f64 = 0.1;

/// The pose with each of its values changed a little.
fn moves(pose: &Pose, reach: f64) -> [Pose; VALUES] {
    std::array::from_fn(|i| {
        let mut step = [0.0; VALUES];
        step[i] = STEP;
        pose.moved(&step, reach)
    })
}

/// How fast a place moves in a direction in the picture when each value of the pose grows.
fn slope(lens: &Lens, moved: &[Lens; VALUES], place: DVec3, out: DVec2) -> [f64; VALUES] {
    let at = lens.project(place);
    moved.each_ref().map(|lens| (lens.project(place) - at).dot(out) / STEP)
}

/// Beyond this many times the usual scatter, something doesn't fit and stops pulling.
const REACH: f64 = 2.0;
/// The largest cost of anything that doesn't fit.
pub const WORST: f64 = REACH * REACH / 2.0;

/// Cost of a residual given in units of its usual scatter, and the weight with which it pulls (Geman and McClure).
pub fn robust(residual: f64) -> (f64, f64) {
    let squared = residual * residual;
    let part = 1.0 / (1.0 + squared / (REACH * REACH));
    (0.5 * squared * part, part * part)
}
