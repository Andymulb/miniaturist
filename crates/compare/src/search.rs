//! Looks at the figure from all sides and finds those from which its outline resembles the photo's outline.

use std::f64::consts::PI;

use glam::{DMat3, DQuat, DVec2, DVec3, Vec2};
use miniaturist_geometry::picture::{PictureSize, outline};
use rayon::prelude::*;

use crate::{
    equations::Equations,
    figure::Figure,
    fit::{Fit, Hints, WORST, robust},
    look::Look,
    outline::Outline,
    pose::Pose,
};

/// Number of directions, evenly spread over the sphere: about 7 degrees apart.
const DIRECTIONS: usize = 840;
/// Size of the figure's radius in a view, in pixels.
const RADIUS: f64 = 44.0;

/// The figure's outline from one direction.
struct View {
    outline: Outline,
    pose: Pose,
}

/// The best pose for each direction, the best first. The costs are shares of the worst possible cost. `figure` should
/// have few triangles. Directions are left out when `stopped` returns true.
pub fn search(figure: &Figure, look: &Look, hints: &Hints, stopped: &(dyn Fn() -> bool + Sync)) -> Vec<Fit> {
    let mut fits: Vec<Fit> = (0..DIRECTIONS)
        .into_par_iter()
        .filter(|_| !stopped())
        .filter_map(|i| {
            let turn = looking_from(direction(i));
            // The model may also lie on its side or stand on its head.
            let rolls = [0.0, 0.5, 1.0, 1.5].map(|half| DQuat::from_rotation_z(half * PI) * turn);
            let usual = 0.15 / figure.reach;
            // The size of the subject in the photo and the focal length that the file tells give another distance. If
            // the photo was cropped, it's wrong.
            let told = hints
                .focal
                .map(|focal| (f64::from(look.side()) / extent(figure, turn) / focal).min(0.5 / figure.reach));
            (std::iter::once(usual).chain(told))
                .flat_map(|nearness| rolls.map(|turn| (turn, nearness)))
                .filter_map(|(turn, nearness)| align(&view(figure, turn, nearness)?, look, hints))
                .min_by(|a, b| a.cost.total_cmp(&b.cost))
        })
        .collect();
    fits.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    fits
}

/// The best fits that look from clearly different directions.
pub fn distinct(fits: &[Fit], degrees: f64, most: usize) -> Vec<Fit> {
    let mut kept: Vec<Fit> = Vec::new();
    for fit in fits {
        let from = fit.pose.towards_camera();
        if kept.len() < most
            && kept.iter().all(|k| k.pose.towards_camera().angle_between(from).to_degrees() > degrees)
        {
            kept.push(*fit);
        }
    }
    kept
}

/// Evenly spread directions: points on a spiral from pole to pole.
fn direction(i: usize) -> DVec3 {
    let z = 1.0 - (2.0 * i as f64 + 1.0) / DIRECTIONS as f64;
    let turn = i as f64 * PI * (3.0 - 5f64.sqrt());
    (DVec2::from_angle(turn) * (1.0 - z * z).sqrt()).extend(z)
}

/// Turns the figure for an eye in some direction that holds its head upright.
fn looking_from(direction: DVec3) -> DQuat {
    let right = DVec3::Z.cross(direction).try_normalize().unwrap_or(DVec3::X);
    DQuat::from_mat3(&DMat3::from_cols(right, direction.cross(right), direction).transpose())
}

/// Longer side of the figure in mm, seen from far away.
fn extent(figure: &Figure, turn: DQuat) -> f64 {
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for p in figure.mesh.positions.iter().step_by((figure.mesh.positions.len() / 1000).max(1)) {
        let p = (turn * (p.as_dvec3() - figure.middle)).truncate();
        (low, high) = (low.min(p), high.max(p));
    }
    (high - low).max_element()
}

fn view(figure: &Figure, turn: DQuat, nearness: f64) -> Option<View> {
    let side = 2.0 * RADIUS + 8.0;
    let scale = RADIUS / figure.reach * (1.0 - (nearness * figure.reach).powi(2)).sqrt();
    let middle = DVec2::splat(side / 2.0);
    let pose = Pose { turn, at: middle, scale, nearness, center: middle };
    let size = PictureSize { width: side as u32, height: side as u32 };
    let picture = outline(&figure.mesh, &pose.lens(figure.middle).camera(), size);
    let cover: Vec<f32> = picture.iter().map(|&v| f32::from(v) / 255.0).collect();
    let outline = Outline::of(&cover, size);
    (!outline.rims.is_empty()).then_some(View { outline, pose })
}

/// How a view is laid over the photo.
struct Placement {
    /// Where the middle of the figure appears in the photo.
    at: Vec2,
    scale: f32,
    /// Turn in the picture in radians, clockwise.
    roll: f32,
}

/// Moves, turns and enlarges a view until its outline lies on the photo's outline as well as possible.
fn align(view: &View, look: &Look, hints: &Hints) -> Option<Fit> {
    const ROUNDS: i32 = 12;
    let middle = view.pose.at.as_vec2();
    let mut placement = start(view, look)?;
    let mut cost = 1.0;
    for round in 0..=ROUNDS {
        // From 9 pixels down to 2.25.
        let scatter = 2.25 * 4f64.powf(1.0 - f64::from(round) / f64::from(ROUNDS));
        let mut equations = Equations::<4>::new(1e-3);
        let turn = Vec2::from_angle(placement.roll);
        let (mut costs, mut counts) = ([0.0; 2], [0.0; 2]);
        let mut pull = |way: usize, rim: usize, target: usize| {
            let (rim, target) = (&view.outline.rims[rim], &look.outline.rims[target]);
            let arm = turn.rotate((rim.at - middle) * placement.scale);
            let apart = placement.at + arm - target.at;
            let agree = turn.rotate(rim.out).dot(target.out);
            let (badness, weight) = robust(f64::from(apart.length()) / scatter);
            counts[way] += 1.0;
            costs[way] += if agree > 0.5 { badness / WORST } else { 1.0 };
            if agree > 0.0 {
                let slope = [target.out.x, target.out.y, arm.dot(target.out), arm.perp().dot(target.out)];
                equations.add(apart.dot(target.out).into(), &slope.map(f64::from), weight * f64::from(agree));
            }
        };
        for (i, rim) in view.outline.rims.iter().enumerate().step_by(2) {
            let at = placement.at + turn.rotate((rim.at - middle) * placement.scale);
            if let Some(target) = look.outline.nearest_facing(at, turn.rotate(rim.out)) {
                pull(0, i, target);
            }
        }
        let back = Vec2::from_angle(-placement.roll);
        for (i, target) in look.outline.rims.iter().enumerate().step_by(2) {
            let at = back.rotate(target.at - placement.at) / placement.scale + middle;
            if let Some(rim) = view.outline.nearest_facing(at, back.rotate(target.out)) {
                pull(1, rim, i);
            }
        }
        cost = (costs[0] / counts[0] + costs[1] / counts[1]) / 2.0;
        if round < ROUNDS {
            let step = equations.solve();
            placement.at += Vec2::new(step[0] as f32, step[1] as f32);
            placement.scale *= step[2].clamp(-0.2, 0.2).exp() as f32;
            placement.roll += step[3].clamp(-0.2, 0.2) as f32;
        }
    }
    let pose = Pose {
        // The picture's Y points down, so its turns go the other way round.
        turn: DQuat::from_rotation_z(-f64::from(placement.roll)) * view.pose.turn,
        at: placement.at.as_dvec2(),
        scale: view.pose.scale * f64::from(placement.scale),
        nearness: view.pose.nearness,
        center: hints.center,
    };
    cost.is_finite().then_some(Fit { cost, pose, without: None })
}

/// Lays the box around a view on the box around the photo's subject.
fn start(view: &View, look: &Look) -> Option<Placement> {
    let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for rim in &view.outline.rims {
        (low, high) = (low.min(rim.at), high.max(rim.at));
    }
    let ratio = (look.high - look.low) / (high - low);
    let scale = (ratio.x * ratio.y).sqrt();
    let at = (look.low + look.high) / 2.0 + scale * (view.pose.at.as_vec2() - (low + high) / 2.0);
    (at.is_finite() && scale > 0.0).then_some(Placement { at, scale, roll: 0.0 })
}
