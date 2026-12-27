//! Sets a raw model upright.

use miniaturist_geometry::{
    Bounds, Mesh, connected,
    glam::{Affine3A, DQuat, DVec3, Quat, Vec3},
    solid::hull,
    voxel::{self, Neighbors, surface_cells},
};
use rayon::prelude::*;

use crate::{FigureError, Note, Placement, Spot, Up, body::CELLS, feet::Skin};

/// Loose parts longer than this part of the figure's height are worth a note. Smaller ones are crumbs.
const CRUMB: f32 = 0.05;

/// A figure that would have to be tipped by more degrees than this stands on purpose the way it does.
const MOST_TILT: f64 = 20.0;

/// Largest surface that a body can have, as a multiple of its longest side squared. Shaggy dogs have up to 4, foam 60.
const MOST_SURFACE: f64 = 100.0;

/// The raw model's main body, upright: height 1, floor at z = 0, middle of its box at x = y = 0, head towards +X.
/// Turning it on its base comes last, so that a turn changes neither the solid body nor the places of repairs.
pub(crate) struct Placed {
    pub mesh: Mesh,
    /// How the raw model was turned, scaled and moved to get there.
    pub way: Affine3A,
    pub notes: Vec<Note>,
}

impl Placed {
    /// The direction here that pointed up in the raw model.
    pub fn came(&self, placement: &Placement) -> Vec3 {
        self.way.transform_vector3(placement.up.direction()).normalize()
    }
}

/// How a figure of this raw model would stand, one unit high, with the head at +X. It is tipped onto its feet, but no leg is
/// fitted. `None` if there would be none. Points at the same place have to be one point.
pub fn stance(model: &Mesh) -> Option<Affine3A> {
    let placed = place(model, &Placement::default()).ok()?;
    let came = placed.came(&Placement::default());
    let Placed { mut mesh, way, .. } = placed;
    let up = Skin::of(&mesh, 1.0).and_then(|skin| skin.upright(came)).unwrap_or(Vec3::Z);
    let tip = Affine3A::from_quat(Quat::from_rotation_arc(up, Vec3::Z));
    mesh.transform(tip);
    let bounds = mesh.bounds()?;
    let floor = bounds.center().with_z(bounds.min.z);
    let one_high = Affine3A::from_scale(Vec3::splat(bounds.size().z.recip()));
    Some(one_high * Affine3A::from_translation(-floor) * tip * way)
}

/// The surface of the largest piece that doesn't touch the body, as a share of the body's surface. Every figure leaves such
/// pieces out. 0 if there is none. Points at the same place have to be one point.
pub fn loose_share(model: &Mesh) -> f64 {
    let Some((body, loose)) = take_apart(model) else { return 0.0 };
    let mut loose: Vec<(f64, Mesh)> = loose.into_iter().map(|part| (part.area(), part)).collect();
    loose.sort_by(|a, b| b.0.total_cmp(&a.0));
    let largest = loose.iter().find(|(_, part)| !is_hollow(&body, part));
    largest.map_or(0.0, |(area, _)| area / body.area())
}

/// Sets a raw model upright, in which points at the same place are one point. Leaves out [`Placement::turn`].
pub(crate) fn place(model: &Mesh, placement: &Placement) -> Result<Placed, FigureError> {
    let (mut mesh, loose) =
        take_apart(model).ok_or_else(|| FigureError::Model("it holds no usable surface".into()))?;
    let (hollows, loose): (Vec<Mesh>, Vec<Mesh>) = loose.into_iter().partition(|part| is_hollow(&mesh, part));
    let flat = || match loose.len() {
        0 => FigureError::Model("it is flat".into()),
        others => {
            FigureError::Model(format!("it falls into {} loose parts, and the largest is flat", others + 1))
        }
    };
    let longest = mesh.bounds().ok_or_else(flat)?.size().max_element();
    if mesh.area() > MOST_SURFACE * f64::from(longest).powi(2) {
        return Err(FigureError::Model("it is a tangle of triangles and not the surface of a body".into()));
    }
    let mut notes = Vec::new();
    let mut way = Affine3A::IDENTITY;
    let turn = |mesh: &mut Mesh, way: &mut Affine3A, by: Affine3A| {
        mesh.transform(by);
        *way = by * *way;
    };
    if placement.up != Up::Z {
        let upright = Quat::from_rotation_arc(placement.up.direction(), Vec3::Z);
        turn(&mut mesh, &mut way, Affine3A::from_quat(upright));
    }
    let heading = heading(&mesh);
    turn(&mut mesh, &mut way, Affine3A::from_rotation_z(-heading));
    if placement.level {
        let upright = DQuat::from_rotation_arc(resting(&mesh, longest).ok_or_else(flat)?, DVec3::NEG_Z);
        let degrees = upright.angle_between(DQuat::IDENTITY).to_degrees();
        if degrees > MOST_TILT {
            notes.push(Note::NotLevelled { degrees: degrees as f32 });
        } else {
            turn(&mut mesh, &mut way, Affine3A::from_quat(upright.as_quat()));
            if degrees >= 1.0 {
                notes.push(Note::Levelled { degrees: degrees as f32 });
            }
        }
    }
    let bounds = mesh.bounds().filter(|bounds| bounds.size().min_element() > 0.0).ok_or_else(flat)?;
    let floor = bounds.center().with_z(bounds.min.z);
    let scale = bounds.size().z.recip();
    turn(&mut mesh, &mut way, Affine3A::from_scale(Vec3::splat(scale)) * Affine3A::from_translation(-floor));
    if left_out(&hollows, way).is_some() {
        let volume: f64 = hollows.iter().map(|hollow| hollow.volume().abs()).sum();
        notes.push(Note::FilledCavities { volume: volume * f64::from(scale).powi(3) });
    }
    notes.splice(0..0, left_out(&loose, way));
    Ok(Placed { mesh, way, notes })
}

/// Splits a model into its body and the loose parts. `None` if it has no usable surface.
///
/// Triangles that share a point belong together. Common edges would not do: raw models have many edges with three and
/// more triangles, and some parts that only touch in points.
fn take_apart(model: &Mesh) -> Option<(Mesh, Vec<Mesh>)> {
    if model.triangles.iter().flatten().any(|&point| point as usize >= model.positions.len()) {
        return None;
    }
    let links = model.triangles.iter().flat_map(|&[a, b, c]| [[a, b], [b, c]]);
    let part_of = connected(model.positions.len(), links);
    let part = |triangle: &[u32; 3]| part_of[triangle[0] as usize];
    let mut triangles = model.triangles.clone();
    triangles.par_sort_by_key(part);
    let parts = triangles.chunk_by(|a, b| part(a) == part(b));
    let mut parts: Vec<Mesh> = parts.map(|triangles| model.with_triangles(triangles.to_vec())).collect();
    let areas: Vec<f64> = parts.iter().map(Mesh::area).collect();
    let largest = (0..areas.len()).rev().max_by(|&a, &b| areas[a].total_cmp(&areas[b]))?;
    // Neither zero nor worked out from coordinates that aren't numbers.
    areas[largest].is_normal().then(|| join_touching(parts.remove(largest), parts))
}

/// Adds the parts to a body that touch it, directly or through others, and returns the rest. Models made by hand often
/// consist of several bodies that only reach into each other, such as legs and eyes. The splinters of models from an AI
/// stay out: they are open, and each has less than 0.05 % of the body's surface.
fn join_touching(mut body: Mesh, others: Vec<Mesh>) -> (Mesh, Vec<Mesh>) {
    let least = 0.005 * body.area();
    // What is farther away than the body is long can't touch it, but would make the cells below too coarse.
    let Some(Bounds { min, max }) = body.bounds() else { return (body, others) };
    let around = (max - min).max_element();
    let is_near = |part: &Mesh| {
        part.bounds().is_some_and(|it| it.min.cmple(max + around).all() && it.max.cmpge(min - around).all())
    };
    let may_belong = |part: &Mesh| is_near(part) && (part.area() > least || part.surface().is_closed());
    let (parts, mut loose): (Vec<Mesh>, Vec<Mesh>) = others.into_iter().partition(may_belong);
    let mut all = body.clone();
    parts.iter().for_each(|part| all.append(part));
    let longest = all.bounds().map_or(0.0, |bounds| bounds.size().max_element());
    let shell = if parts.is_empty() { None } else { surface_cells(&all, longest / CELLS, 1).ok() };
    let Some(shell) = shell else {
        loose.extend(parts);
        return (body, loose);
    };
    let labels = voxel::parts(&shell, Neighbors::All).labels;
    let label = |part: &Mesh| {
        let cells = part.positions.iter().filter_map(|&point| labels.cell_at(point));
        // Rounding can put a point into an empty cell, but not all of them.
        cells.map(|cell| labels.cells[labels.index(cell)]).find(|&label| label > 0)
    };
    let of_body = label(&body);
    for part in parts {
        if label(&part) == of_body { body.append(&part) } else { loose.push(part) }
    }
    (body, loose)
}

/// A closed part inside the body that faces the other way is a hollow. The body becomes solid there.
fn is_hollow(body: &Mesh, part: &Mesh) -> bool {
    part.surface().is_closed() && part.volume().signum() * turns_around(body, part.positions[0]) < -0.5
}

/// How often a surface goes around a point: once inside a body, -1 times if it faces inwards, and 0 times outside. Holes
/// only make the number less exact.
fn turns_around(mesh: &Mesh, point: Vec3) -> f64 {
    // Half of the angle that a triangle fills, seen from the point.
    let angle = |&triangle: &[u32; 3]| {
        let [a, b, c] = mesh.corners(triangle).map(|corner| (corner - point).as_dvec3());
        let [la, lb, lc] = [a, b, c].map(DVec3::length);
        a.dot(b.cross(c)).atan2(la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb)
    };
    let angles: Vec<f64> = mesh.triangles.par_iter().map(angle).collect();
    angles.iter().sum::<f64>() / std::f64::consts::TAU
}

/// Middle and area of every triangle.
fn patches(mesh: &Mesh) -> Vec<(DVec3, f64)> {
    let patch = |&triangle: &[u32; 3]| {
        let [a, b, c] = mesh.corners(triangle).map(|corner| corner.as_dvec3());
        ((a + b + c) / 3.0, (b - a).cross(c - a).length() / 2.0)
    };
    mesh.triangles.par_iter().map(patch).collect()
}

/// Middle of the surface.
fn middle(patches: &[(DVec3, f64)]) -> DVec3 {
    let sum = patches.iter().fold(DVec3::ZERO, |sum, (place, area)| sum + place * area);
    sum / patches.iter().map(|patch| patch.1).sum::<f64>()
}

/// Angle from +X to the head, seen from above: along the longer side, towards the end with the highest points. A body that
/// is as long as wide keeps its direction.
fn heading(mesh: &Mesh) -> f32 {
    let middle = middle(&patches(mesh));
    let [mut xx, mut xy, mut yy] = [0.0; 3];
    for &triangle in &mesh.triangles {
        let [a, b, c] = mesh.corners(triangle).map(|corner| corner.as_dvec3() - middle);
        let area = (b - a).cross(c - a).length();
        // These four stand for all points of the triangle, however large it is.
        for way in [a, b, c, a + b + c] {
            xx += way.x * way.x * area;
            xy += way.x * way.y * area;
            yy += way.y * way.y * area;
        }
    }
    // Longer by at least 2 %. Less is chance.
    let has_longer_side = (xx - yy).hypot(2.0 * xy) > 0.02 * (xx + yy);
    let along = if has_longer_side { (2.0 * xy).atan2(xx - yy) / 2.0 } else { 0.0 };
    let (low, high) = mesh.positions.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.z), h.max(p.z)));
    // The uppermost tenth.
    let top: Vec<DVec3> =
        mesh.positions.iter().filter(|p| p.z >= high - 0.1 * (high - low)).map(|p| p.as_dvec3()).collect();
    let head = top.iter().sum::<DVec3>() / top.len() as f64 - middle;
    let is_ahead = head.x * along.cos() + head.y * along.sin() >= 0.0;
    (if is_ahead { along } else { along + std::f64::consts::PI }) as f32
}

/// Direction in which the floor lies once the body has come to rest on it. `None` for a flat one.
///
/// A body that isn't at rest tips over the side of its hull below its middle, again and again, until its middle can't
/// sink any further.
fn resting(mesh: &Mesh, longest: f32) -> Option<DVec3> {
    // In whole numbers, the direction of a side is exact however narrow it is, and a finely divided ball has fewer
    // sides.
    let scale = 1e4 / longest;
    let points: Vec<Vec3> = mesh.positions.par_iter().map(|&point| (point * scale).round()).collect();
    let hull = hull(&points).ok()?;
    let middle = middle(&patches(mesh)) * f64::from(scale);
    let side = |&triangle: &[u32; 3]| {
        let [a, b, c] = hull.corners(triangle).map(|corner| corner.as_dvec3());
        let out = (b - a).cross(c - a).normalize_or_zero();
        (out, out.dot(a - middle))
    };
    let sides: Vec<(DVec3, f64)> = hull.triangles.par_iter().map(side).collect();
    let (mut down, mut height) = (DVec3::NEG_Z, f64::INFINITY);
    loop {
        let below = sides.iter().filter(|(out, _)| out.dot(down) > 0.0);
        let hit = below.min_by(|a, b| (a.1 / a.0.dot(down)).total_cmp(&(b.1 / b.0.dot(down))));
        match hit {
            Some(&(out, reach)) if reach < height => (down, height) = (out, reach),
            _ => return Some(down),
        }
    }
}

/// Tells about parts that were left out if they are more than crumbs. `way` leads from there to the placed model.
pub(crate) fn left_out(loose: &[Mesh], way: Affine3A) -> Option<Note> {
    let boxes = loose.iter().filter_map(|part| {
        let placed: Vec<Vec3> = part.positions.iter().map(|&point| way.transform_point3(point)).collect();
        Bounds::of(&placed)
    });
    let sizes = boxes.map(|bounds| (bounds.size().max_element(), bounds.center()));
    let long: Vec<(f32, Vec3)> = sizes.filter(|(length, _)| *length > CRUMB).collect();
    let (length, at) = *long.iter().rev().max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(Note::LooseParts { count: long.len(), at: Spot::from_mm(at, 1.0), length })
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        glam::{Vec2, vec3},
        solid::union,
    };

    use super::*;
    use crate::{
        body::close,
        shapes::{LEGS, animal, ball, block, raw, rod, without},
    };

    fn placed(model: &Mesh) -> Placed {
        place(model, &Placement::default()).unwrap()
    }

    /// Largest distance between points with the same number.
    fn apart(a: &Placed, b: &Placed) -> f32 {
        let pairs = a.mesh.positions.iter().zip(&b.mesh.positions);
        pairs.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
    }

    #[test]
    fn stands_the_same_whatever_way_it_came() {
        let mut model = animal(4.0);
        let as_built = placed(&model);
        assert_eq!(as_built.notes, []);
        let bounds = as_built.mesh.bounds().unwrap();
        assert!(bounds.min.z.abs() < 1e-5 && (bounds.max.z - 1.0).abs() < 1e-5, "{bounds:?}");
        assert!(bounds.center().truncate().length() < 1e-5, "{bounds:?}");
        let top = as_built.mesh.positions.iter().max_by(|a, b| a.z.total_cmp(&b.z)).unwrap();
        assert!(top.x > 0.2, "the head is at {top}");

        let (turned, moved) = (Quat::from_rotation_z(2.3), vec3(4.0, -1.0, 7.0));
        model.transform(Affine3A::from_scale_rotation_translation(Vec3::splat(0.013), turned, moved));
        assert!(apart(&placed(&model), &as_built) < 1e-3);

        for up in Up::ALL {
            let mut model = model.clone();
            model.transform(Affine3A::from_quat(Quat::from_rotation_arc(Vec3::Z, up.direction())));
            let with = |up| place(&model, &Placement { up, ..Placement::default() }).unwrap();
            assert!(apart(&with(up), &as_built) < 1e-3, "{up:?}");
        }
    }

    #[test]
    fn boxes_stand_straight() {
        // One as long as wide, in small triangles and in large ones, and a longer one. Two have no lid.
        let cube = block(Vec3::ZERO, Vec3::splat(10.0));
        let long = block(Vec3::ZERO, vec3(13.0, 10.0, 10.0));
        let [open, open_long] = [&cube, &long].map(|solid| {
            let is_lid = |t: &[u32; 3]| t.iter().all(|&point| solid.positions[point as usize].z > 9.0);
            solid.with_triangles(solid.triangles.iter().filter(|t| !is_lid(t)).copied().collect())
        });
        for (model, length) in [(raw(&cube), 1.0), (open, 1.0), (open_long, 1.3)] {
            let size = placed(&model).mesh.bounds().unwrap().size();
            assert!(size.distance(vec3(length, 1.0, 1.0)) < 0.01, "{size}");
        }
    }

    #[test]
    fn sets_a_tipped_model_on_its_feet() {
        let as_built = placed(&animal(4.0));
        let tipped = |degrees: f32, level| {
            let mut model = animal(4.0);
            model.transform(Affine3A::from_rotation_y(degrees.to_radians()));
            place(&model, &Placement { level, ..Placement::default() }).unwrap()
        };
        let levelled = tipped(8.0, true);
        assert!(apart(&levelled, &as_built) < 1e-3);
        let notes = &levelled.notes[..];
        assert!(matches!(notes, [Note::Levelled { degrees }] if (degrees - 8.0).abs() < 0.05), "{notes:?}");
        // Too little to talk about, on purpose, and so much that it can only be meant that way.
        assert_eq!(tipped(0.5, true).notes, []);
        assert_eq!(tipped(8.0, false).notes, []);
        assert!(apart(&tipped(8.0, false), &as_built) > 0.1);
        let notes = &tipped(35.0, true).notes[..];
        assert!(matches!(notes, [Note::NotLevelled { degrees }] if *degrees > 20.0), "{notes:?}");
    }

    #[test]
    fn tells_about_loose_parts_but_not_about_crumbs() {
        let body = animal(4.0);
        let bounds = body.bounds().unwrap();
        let mut model = body.clone();
        model.append(&ball(vec3(0.0, 40.0, 20.0), 2.0));
        assert_eq!(placed(&model).notes, []);
        model.append(&rod(Vec2::new(-50.0, 0.0), [40.0, 55.0], 2.0));
        model.append(&rod(Vec2::new(50.0, 0.0), [40.0, 50.0], 2.0));
        let placed = placed(&model);
        assert_eq!(placed.mesh.triangles.len(), body.triangles.len());
        let [Note::LooseParts { count: 2, at, length }] = placed.notes[..] else {
            panic!("{:?}", placed.notes)
        };
        let height = bounds.size().z;
        assert!((length - 15.0 / height).abs() < 1e-3, "{length}");
        let middle = (vec3(-50.0, 0.0, 47.5) - bounds.center().with_z(bounds.min.z)) / height;
        assert!(at.to_mm(1.0).distance(middle) < 1e-3, "{at:?} instead of {middle}");
    }

    #[test]
    fn a_loose_piece_is_measured_and_a_hollow_is_none() {
        let body = animal(4.0);
        assert_eq!(loose_share(&body), 0.0);
        let mut model = body.clone();
        let mut hollow = ball(Vec3::Z * 55.0, 8.0);
        hollow.invert();
        model.append(&hollow);
        assert_eq!(loose_share(&model), 0.0);
        for radius in [1.0, 3.0] {
            let piece = ball(vec3(0.0, 60.0, 20.0), radius);
            model.append(&piece);
            let share = piece.area() / body.area();
            assert!((loose_share(&model) / share - 1.0).abs() < 1e-3, "{share}");
        }
        assert_eq!(loose_share(&Mesh::default()), 0.0);
    }

    #[test]
    fn bodies_that_reach_into_each_other_belong_together() {
        let trunk = block(vec3(-30.0, -15.0, 20.0), vec3(30.0, 15.0, 70.0));
        let eye = ball(vec3(32.0, 0.0, 60.0), 2.0);
        let mut legs = LEGS.map(|at| rod(at, [0.0, 25.0], 4.0));
        let solid = union(&[&trunk, &eye, &legs[0], &legs[1], &legs[2], &legs[3]]).unwrap();
        // One leg is a tube, and one was mirrored, so that its surface faces inwards.
        legs[0] = without(&raw(&legs[0]), |p| p.z > 24.0);
        legs[1].invert();
        let mut model = trunk;
        legs.iter().chain([&eye]).for_each(|part| model.append(part));
        // This one hangs in the air.
        model.append(&ball(vec3(0.0, 0.0, 90.0), 5.0));
        let mut placed = placed(&model);
        let [Note::LooseParts { count: 1, length, .. }] = placed.notes[..] else {
            panic!("{:?}", placed.notes)
        };
        assert!((length - 10.0 / 70.0).abs() < 0.01, "{length}");
        placed.mesh.transform(Affine3A::from_scale(Vec3::splat(70.0)));
        let volume = close(&placed.mesh).unwrap().cells.volume() / solid.volume();
        assert!((1.0..1.03).contains(&volume), "{volume}");
    }

    #[test]
    fn a_hollow_is_filled_and_not_left_out() {
        let mut model = animal(4.0);
        let height = f64::from(model.bounds().unwrap().size().z);
        let mut hollow = ball(Vec3::Z * 55.0, 8.0);
        let inside = hollow.volume();
        hollow.invert();
        model.append(&hollow);
        let notes = placed(&model).notes;
        let [Note::FilledCavities { volume }] = notes[..] else { panic!("{notes:?}") };
        assert!((volume * height.powi(3) / inside - 1.0).abs() < 1e-3, "{volume}");
    }

    #[test]
    fn only_what_lies_inside_the_body_is_a_hollow() {
        // Programs that mirror a part or a whole model often leave its surface facing the wrong way.
        for (at, is_hollow) in [(vec3(0.0, 0.0, 55.0), true), (vec3(0.0, 60.0, 20.0), false)] {
            let mut part = ball(at, 8.0);
            part.invert();
            let mut model = animal(4.0);
            model.append(&part);
            for _ in 0..2 {
                let notes = placed(&model).notes;
                let is_told = matches!(notes[..], [Note::FilledCavities { .. }]);
                assert!(notes.len() == 1 && is_told == is_hollow, "{at}: {notes:?}");
                model.invert();
            }
        }
    }

    #[test]
    fn a_crumb_far_away_joins_nothing() {
        let mut model = animal(4.0);
        // A post beside the body, and a crumb 20 times as far away as the body is long.
        model.append(&block(vec3(-10.0, 17.0, 0.0), vec3(10.0, 22.0, 90.0)));
        model.append(&block(vec3(2000.0, 0.0, 0.0), vec3(2001.0, 1.0, 1.0)));
        let notes = placed(&model).notes;
        assert!(matches!(notes[..], [Note::LooseParts { count: 1, .. }]), "{notes:?}");
    }

    #[test]
    fn a_body_tips_until_it_rests() {
        // A block with a narrow sole. Tipped by 15 degrees, it first falls onto the slope beside the sole.
        let ring = |half: f32, z: f32| {
            [-half, half].into_iter().flat_map(move |x| [-15.0, 15.0].map(|y| vec3(x, y, z)))
        };
        let corners: Vec<Vec3> = ring(4.0, 0.0).chain(ring(14.0, 1.76)).chain(ring(14.0, 40.0)).collect();
        let mut model = hull(&corners).unwrap();
        model.transform(Affine3A::from_rotation_y(15f32.to_radians()));
        let notes = placed(&model).notes;
        assert!(
            matches!(notes[..], [Note::Levelled { degrees }] if (degrees - 15.0).abs() < 0.1),
            "{notes:?}"
        );
    }

    #[test]
    fn a_splinter_belongs_to_the_body_if_they_share_a_point() {
        let mut model = ball(Vec3::ZERO, 3.0);
        let triangles = model.triangles.len();
        let at = model.positions[7];
        model.append(&Mesh::new(vec![at, at * 1.02, at + Vec3::splat(0.05)], vec![[0, 1, 2]]));
        assert_eq!(placed(&model).mesh.triangles.len(), triangles);
        model.weld();
        assert_eq!(placed(&model).mesh.triangles.len(), triangles + 1);
    }

    #[test]
    fn refuses_what_is_no_body() {
        let corners = vec![Vec3::ZERO, Vec3::X, Vec3::Y, vec3(1.0, 1.0, 0.0)];
        let square = Mesh::new(corners.clone(), vec![[0, 1, 2], [2, 1, 3]]);
        let pointless = Mesh::new(corners, vec![[0, 1, 2], [2, 1, 4]]);
        let line = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::X * 2.0], vec![[0, 1, 2]]);
        let mut broken = ball(Vec3::ZERO, 1.0);
        broken.positions[7].y = f32::NAN;
        let mut squares = square.clone();
        squares.append(&Mesh::new(
            square.positions.iter().map(|p| p + Vec3::Z).collect(),
            square.triangles.clone(),
        ));
        // Each triangle goes right through the body.
        let mut tangle = ball(Vec3::ZERO, 1.0);
        let points = tangle.positions.len() as u32;
        tangle.triangles.extend((0..1000).map(|i| [i, (i + points / 3) % points, (i + points / 2) % points]));
        for (model, reason) in [
            (Mesh::default(), "no usable surface"),
            (line, "no usable surface"),
            (broken, "no usable surface"),
            (pointless, "no usable surface"),
            (square, "it is flat"),
            (squares, "it falls into 2 loose parts, and the largest is flat"),
            (tangle, "a tangle of triangles"),
        ] {
            for level in [true, false] {
                let placement = Placement { level, ..Placement::default() };
                let error = place(&model, &placement).err().expect(reason).to_string();
                assert!(error.contains(reason), "{error}");
            }
        }
    }
}
