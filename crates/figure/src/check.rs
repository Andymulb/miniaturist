mod cure;
mod legs;
mod stand;
mod thin;

use miniaturist_geometry::{
    Bounds, Grid, Mesh,
    glam::{Vec2, Vec3, Vec3Swizzles},
    voxel::{Neighbors, fill_holes, mark_inside, parts},
};
use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    BaseShape, FigureError, Method, NameFit, Recipe, Repair, Stand,
    cells::{grow, middle, minus},
    repair,
    strengthen::Strengths,
};
use cure::Trial;
pub(crate) use stand::how_it_stands;

/// Answer to the question "Can it be printed?".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrintReport {
    /// True if nothing was found that spoils the print. Warnings may remain.
    pub passed: bool,
    /// The method it was checked for.
    pub method: Method,
    /// Problems, the worst first.
    pub findings: Vec<Finding>,
    /// Length, width and height in mm.
    pub size: Vec3,
    /// Volume in mm³.
    pub volume: f64,
    /// Diameter of the thinnest leg in mm, and the place on the finished figure where it is that thin.
    pub thinnest_leg: Option<(f32, Vec3)>,
    /// How far every thickness can be off, in mm.
    pub accuracy: f32,
}

/// One problem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// What is wrong.
    #[serde(flatten)]
    pub kind: FindingKind,
    /// How bad it is.
    pub severity: Severity,
    /// Where it is, in mm on the finished figure.
    pub at: Vec3,
    /// What helps, ready to be carried out.
    pub suggestion: Option<Cure>,
}

/// What helps against a problem.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cure {
    /// A repair for the recipe.
    Repair(Repair),
    /// Letting the app set a part by itself again, as far as that causes the problem, see [`Recipe::fit`].
    Fit(Part),
    /// Another place for the name, and if that isn't enough, another direction or size.
    FitName(NameFit),
}

/// The parts of the way a figure stands that people can set by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// How the figure is tipped, and how deep it stands.
    Stand,
    /// Size and place of the base.
    Base,
    /// Size, direction and place of the name.
    Name,
}

impl Cure {
    /// The repair, if it is one.
    pub fn repair(self) -> Option<Repair> {
        match self {
            Self::Repair(repair) => Some(repair),
            Self::Fit(_) | Self::FitName(_) => None,
        }
    }

    /// The part that fits afterwards, if it is no repair.
    pub fn part(self) -> Option<Part> {
        match self {
            Self::Repair(_) => None,
            Self::Fit(part) => Some(part),
            Self::FitName(_) => Some(Part::Name),
        }
    }

    /// Changes a recipe so that the problem is gone.
    pub fn apply(self, recipe: &mut Recipe) {
        match self {
            Self::Repair(repair) => recipe.repairs.push(repair),
            Self::Fit(part) => recipe.fit(part),
            Self::FitName(name) => name.apply(&mut recipe.base),
        }
    }
}

/// How bad a problem is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The print will fail or fall apart.
    Fails,
    /// Look at it before printing.
    Warning,
}

/// What is wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub enum FindingKind {
    /// Feet end in the air that would stand if the app set the figure on its feet.
    FootHangs {
        /// How many.
        feet: usize,
        /// How far the highest of them is above the base in mm, or above the ground without one.
        #[serde(rename = "gap_mm")]
        gap: f32,
    },
    /// The figure has legs, but the app didn't find a way to set it on them.
    NotOnFeet,
    /// The figure stands beside the flat top of its base.
    BesideBase {
        /// How many feet reach over the edge. 0 if it is the underside of the figure.
        feet: usize,
        /// How far, in mm.
        #[serde(rename = "over_mm")]
        over: f32,
    },
    /// The name reaches beyond the flat top of the base. What is outside is cut off.
    NameOverEdge {
        /// How far, in mm.
        #[serde(rename = "over_mm")]
        over: f32,
    },
    /// The figure stands on the name.
    NameCovered,
    /// The centre of mass isn't far enough inside the footprint.
    Topples {
        /// The figure falls over when it is tipped by this angle. Below 0, it can't stand at all.
        degrees: f32,
    },
    /// A space inside, without an opening wider than [`WIDEST_OPENING`].
    HiddenCavity {
        /// Volume in mm³.
        #[serde(rename = "volume_mm3")]
        volume: f64,
    },
    /// A leg too thin to carry the figure.
    ThinLeg {
        /// Diameter in mm.
        #[serde(rename = "diameter_mm")]
        diameter: f32,
        /// Diameter it should have in mm.
        #[serde(rename = "wanted_mm")]
        wanted: f32,
        /// Height above the base in mm.
        #[serde(rename = "height_mm")]
        height: f32,
    },
    /// A part too thin to come out whole.
    ThinPart {
        /// Longest side of the box around it, in mm.
        #[serde(rename = "length_mm")]
        length: f32,
        /// Volume in mm³.
        #[serde(rename = "volume_mm3")]
        volume: f64,
        /// Thickness it should have in mm.
        #[serde(rename = "wanted_mm")]
        wanted: f32,
    },
}

/// A figure that can be tipped by fewer degrees falls over as soon as somebody bumps into the table.
const STEADY: f32 = 5.0;

/// Edge length in mm of the cells in which thickness is measured: a sixth of the thinnest wall that the check accepts for a
/// 0.4 mm nozzle.
///
/// Above 95 to 145 mm of height, depending on the width, figures get wider cells, at 300 mm about 0.45 to 0.65 mm. A
/// thickness can be wrong by one cell. So on a large figure, parts may pass that are half as thick as they should be, and
/// others may be reported that are just thick enough.
const CELL: f32 = 0.2;

/// With this many cells, the check needs 1.2 GB of memory, and less than 2 GB together with a large raw model.
const MOST_CELLS: f32 = 160e6;

/// Checks the finished figure of a recipe, standing on z = 0. `base_top` is the upper side of its base in mm, `room` the
/// box around the figure alone before it was set there. `strengths` tells how strongly each repair of the recipe worked at
/// a place of the body, and `findings` are what was found on the way there.
pub(crate) fn check(
    finished: &Mesh,
    base_top: f32,
    stand: &Stand,
    room: Bounds,
    recipe: &Recipe,
    strengths: &Strengths,
    mut findings: Vec<Finding>,
) -> Result<PrintReport, FigureError> {
    let bounds = finished.bounds().ok_or_else(|| FigureError::Model("nothing is left of it".into()))?;
    let (volume, center) = finished.volume_and_center();
    let center = center.as_vec3();
    let degrees = tipping_angle(finished, bounds.min.z, center);
    if degrees < STEADY {
        let severity = if degrees > 0.0 { Severity::Warning } else { Severity::Fails };
        let suggestion = (!recipe.base.is_automatic()).then_some(Cure::Fit(Part::Base));
        findings
            .push(Finding { suggestion, ..Finding::new(FindingKind::Topples { degrees }, severity, center) });
    }

    // Thickness is measured where the figure was made, in cells that begin at whole multiples of their width. So neither
    // the base nor a turn on it changes what is found.
    let way = stand.turned();
    let (mut figure, base_top) = (finished.clone(), base_top - stand.shift.z);
    figure.transform(way.inverse());
    // In steps of 0.05 mm, so that a small change of the figure hardly ever changes all cells.
    let pitch = CELL.max(((room.size().element_product() / MOST_CELLS).cbrt() * 20.0).ceil() / 20.0);
    let margin = (WIDEST_OPENING / pitch).ceil() + 1.0;
    let (low, high) = ((room.min / pitch).floor() - margin, (room.max / pitch).ceil() + margin);
    let mut cells = Grid::filled((high - low).as_uvec3(), low * pitch, pitch, false);
    mark_inside(&figure, &mut cells);

    let limits = recipe.method.limits();
    let on_body = |place: Vec3| stand.spot_unturned(place).to_mm(1.0);
    let added = repair::added(&recipe.repairs, 0.0, strengths);
    let already = |place: Vec3| added(on_body(place));
    let was_tried = |place: Vec3, within: f32, wall: f32| {
        let is_there = |repair: &Repair| match *repair {
            Repair::Thicken { at, below_mm: Some(below), .. } => {
                below >= wall && at.to_mm(1.0).distance(on_body(place)) * stand.height_mm <= within
            }
            _ => false,
        };
        recipe.repairs.iter().any(is_there)
    };
    let trial = Trial {
        cells: &cells,
        base_top,
        height: room.size().z,
        stand,
        already: &already,
        was_tried: &was_tried,
    };
    // Without a base, a round foot touches the floor in a small patch. That's no weak place.
    let bottom = if recipe.base.shape == BaseShape::None { base_top + limits.leg / 2.0 } else { base_top };
    let legs = legs::legs(&cells, bottom, room, limits.leg);
    let mut measured: Vec<Finding> = legs.par_iter().filter_map(|leg| leg.finding(&trial, &limits)).collect();
    measured.extend(thin::thin_parts(&cells, &trial, &limits));
    measured.extend(cavities(&cells));
    findings.extend(measured.into_iter().map(|it| Finding { at: way.transform_point3(it.at), ..it }));
    findings.sort_by_key(|finding| finding.severity);
    let thinnest = legs.iter().map(legs::Leg::thinnest).min_by(|a, b| a.0.total_cmp(&b.0));
    Ok(PrintReport {
        passed: findings.iter().all(|finding| finding.severity != Severity::Fails),
        method: recipe.method,
        findings,
        size: bounds.size(),
        volume,
        thinnest_leg: thinnest.map(|(diameter, at)| (diameter, way.transform_point3(at))),
        accuracy: pitch,
    })
}

impl Finding {
    /// A problem without a repair that is known to help.
    fn new(kind: FindingKind, severity: Severity, at: Vec3) -> Self {
        Self { kind, severity, at, suggestion: None }
    }
}

/// How far a body can be tipped before it falls over, in degrees: until its centre of mass is above the side of its footprint
/// that is the closest.
fn tipping_angle(body: &Mesh, floor: f32, center: Vec3) -> f32 {
    let feet = body.positions.iter().filter(|p| p.z < floor + 0.5);
    let feet: Vec<Vec2> = feet.map(|p| p.xy() - center.xy()).collect();
    let reach = |quarter: u16| {
        let way = Vec2::from_angle((f32::from(quarter) / 4.0).to_radians());
        feet.iter().map(|foot| foot.dot(way)).fold(f32::NEG_INFINITY, f32::max)
    };
    let shortest = (0..4 * 360).map(reach).fold(f32::INFINITY, f32::min);
    shortest.atan2(center.z - floor).to_degrees()
}

/// Spaces inside with openings up to this width count as closed, in mm.
pub const WIDEST_OPENING: f32 = 2.0;

/// Finds the spaces inside that nothing can get out of, such as the inside of a hollow leg with a slit, the largest first.
fn cavities(cells: &Grid<bool>) -> Vec<Finding> {
    /// Volume in mm³ of the smallest one worth telling. Little pockets under the fur of a lying animal do no harm.
    const SMALLEST: f64 = 80.0;
    let radius = WIDEST_OPENING / 2.0 / cells.pitch;
    let shut = grow(cells, radius);
    let mut filled = shut.clone();
    fill_holes(&mut filled);
    let inside = minus(&filled, &shut);
    if !inside.cells.contains(&true) {
        return Vec::new();
    }
    // Closing the openings made the spaces smaller too.
    let spaces = parts(&grow(&inside, radius), Neighbors::Faces);
    let volume = |size: usize| size as f64 * f64::from(cells.pitch).powi(3);
    let mut large: Vec<_> = (1..).zip(spaces.sizes).filter(|(_, size)| volume(*size) >= SMALLEST).collect();
    large.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    let finding = |(number, size): (u32, usize)| {
        let places = spaces.labels.centers(|label| label == number);
        Finding::new(FindingKind::HiddenCavity { volume: volume(size) }, Severity::Warning, middle(&places))
    };
    large.into_iter().map(finding).collect()
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        glam::{Affine3A, Quat, Vec2, vec3},
        solid::{difference, hull, union},
    };

    use super::*;
    use crate::{
        Base,
        shapes::{LEGS, animal, ball, block, ellipsoid, rod, sitting},
    };

    /// Height of the figures in mm.
    const HEIGHT: f32 = 40.0;

    /// How a figure stands that was moved, but neither turned nor tipped.
    fn upright(height_mm: f32, shift: Vec3) -> Stand {
        let (tip, legs, from_model) = (Quat::IDENTITY, Vec::new(), Affine3A::IDENTITY);
        Stand { height_mm, turn: 0.0, tip, legs, shift, from_model }
    }

    /// Scales a figure, sinks it 1 mm into a plate that is 4 mm thick, and checks it.
    fn report(figure: &Mesh) -> PrintReport {
        let scale = HEIGHT / figure.bounds().unwrap().size().z;
        let mut figure = figure.clone();
        figure.transform(Affine3A::from_scale(Vec3::splat(scale)));
        let room = figure.bounds().unwrap();
        let stand = upright(HEIGHT, Vec3::Z * 3.0);
        figure.transform(stand.way());
        let mut plate = rod(Vec2::ZERO, [0.0, 4.0], 1.0);
        plate.transform(Affine3A::from_scale(vec3(20.0, 10.0, 1.0)));
        check(
            &union(&[&figure, &plate]).unwrap(),
            4.0,
            &stand,
            room,
            &Recipe::default(),
            &Strengths::default(),
            Vec::new(),
        )
        .unwrap()
    }

    /// Checks something that stands by itself.
    fn report_alone(figure: &Mesh) -> PrintReport {
        let stand = upright(HEIGHT, Vec3::ZERO);
        let base = Base { shape: BaseShape::None, ..Base::default() };
        let recipe = Recipe { base, ..Recipe::default() };
        check(figure, 0.0, &stand, figure.bounds().unwrap(), &recipe, &Strengths::default(), Vec::new())
            .unwrap()
    }

    fn thin_legs(report: &PrintReport) -> Vec<&Finding> {
        report.findings.iter().filter(|finding| matches!(finding.kind, FindingKind::ThinLeg { .. })).collect()
    }

    #[test]
    fn finds_the_weak_ankle_but_takes_no_bump_for_a_leg() {
        let sturdy = report(&animal(4.0));
        assert_eq!((sturdy.passed, &sturdy.findings[..]), (true, &[][..]));
        let (diameter, at) = sturdy.thinnest_leg.unwrap();
        assert!((diameter - 8.0 * HEIGHT / 97.0).abs() < 0.1, "{diameter}");
        assert!(LEGS.iter().any(|leg| at.truncate().distance(*leg * HEIGHT / 97.0) < 0.2), "{at}");

        for (ankle, severity, passed) in [(2.6, Severity::Warning, true), (1.2, Severity::Fails, false)] {
            let report = report(&animal(ankle));
            let [weak] = thin_legs(&report)[..] else { panic!("{:?}", report.findings) };
            assert_eq!((report.passed, weak.severity), (passed, severity));
            let FindingKind::ThinLeg { diameter, wanted, height } = weak.kind else { unreachable!() };
            assert!((diameter - 2.0 * ankle * HEIGHT / 97.0).abs() < 0.1 && wanted == 2.5, "{diameter}");
            let at = weak.at;
            assert!(at.truncate().distance(LEGS[0] * HEIGHT / 97.0) < 0.2, "{at}");
            assert!((at.z - 4.0 - height).abs() < 1e-3 && (0.0..5.0).contains(&height), "{height}");
            assert!(matches!(weak.suggestion, Some(Cure::Repair(Repair::Thicken { below_mm: None, .. }))));
        }
    }

    #[test]
    fn a_tuft_that_ends_in_the_air_is_no_leg() {
        let tuft = rod(LEGS[0] - Vec2::X * 15.0, [0.0, 20.0], 2.0);
        let foot = rod(LEGS[0] - Vec2::X * 7.0, [0.0, 4.0], 12.0);
        let report = report(&union(&[&animal(4.0), &tuft, &foot]).unwrap());
        assert!(thin_legs(&report).is_empty(), "{:?}", report.findings);
    }

    #[test]
    fn finds_a_leg_that_is_nearly_cut_through() {
        let (at, half) = (LEGS[0].extend(15.0), vec3(6.0, 6.0, 1.0));
        let cut = difference(&block(at - half, at + half), &rod(LEGS[0], [10.0, 20.0], 0.6)).unwrap();
        let report = report(&difference(&animal(4.0), &cut).unwrap());
        assert_eq!((report.passed, thin_legs(&report).len()), (false, 1), "{:?}", report.findings);
    }

    #[test]
    fn a_blade_of_grass_beside_the_figure_is_no_leg() {
        let corners =
            [vec3(-10.0, 0.0, 0.0), vec3(-8.0, 1.5, 0.0), vec3(-8.0, -1.5, 0.0), vec3(-9.0, 0.0, 13.0)];
        let (body, blade) = (block(vec3(-5.0, -5.0, 0.0), vec3(5.0, 5.0, 40.0)), hull(&corners).unwrap());
        let report = report(&union(&[&body, &blade]).unwrap());
        assert_eq!((report.passed, report.thinnest_leg), (true, None), "{:?}", report.findings);
    }

    #[test]
    fn a_leg_ends_where_it_joins_the_body() {
        // Two legs carry the body where it begins. Beside the third one, a thin strand goes on to an overhang.
        let parts = [
            rod(Vec2::new(-10.0, -5.0), [0.0, 6.0], 2.0),
            rod(Vec2::new(-10.0, 5.0), [0.0, 6.0], 2.0),
            rod(Vec2::new(10.0, 0.0), [0.0, 10.0], 2.0),
            block(vec3(-18.0, -8.0, 5.0), vec3(5.0, 8.0, 11.0)),
            block(vec3(-18.0, -8.0, 10.0), vec3(10.5, 8.0, 40.0)),
            block(vec3(11.2, -0.5, 9.0), vec3(12.0, 0.5, 12.0)),
            block(vec3(5.0, -8.0, 11.2), vec3(14.0, 8.0, 40.0)),
        ];
        let report = report_alone(&union(&parts.each_ref()).unwrap());
        assert!((report.thinnest_leg.unwrap().0 - 4.0).abs() < 0.1, "{:?}", report.thinnest_leg);
    }

    #[test]
    fn a_strand_beside_a_leg_is_no_leg() {
        // It leaves the leg at half its height and ends at the belly.
        let [bridge, strand] = [([20.0, 23.0], 3.0), ([20.0, 46.0], 1.0)]
            .map(|(heights, radius)| rod(LEGS[2] - Vec2::X * 6.0, heights, radius));
        let report = report(&union(&[&animal(4.0), &bridge, &strand]).unwrap());
        assert!(thin_legs(&report).is_empty(), "{:?}", report.findings);
    }

    #[test]
    fn round_feet_touch_the_floor_in_a_small_patch() {
        // One foot ends a little above the floor.
        let feet = [vec3(-7.0, 0.0, 1.5), vec3(7.0, 7.0, 1.5), vec3(7.0, -7.0, 1.8)];
        let mut parts = vec![block(vec3(-10.0, -10.0, 12.0), vec3(10.0, 10.0, 40.0))];
        for foot in feet {
            parts.extend([ball(foot, 1.5), rod(foot.truncate(), [foot.z, 14.0], 1.5)]);
        }
        let report = report_alone(&union(&parts.iter().collect::<Vec<_>>()).unwrap());
        assert!(thin_legs(&report).is_empty(), "{:?}", report.findings);
    }

    #[test]
    fn a_body_can_stand_on_a_single_stem() {
        let mushroom = |stem: f32| {
            let cap = ellipsoid(vec3(0.0, 0.0, 22.0), vec3(12.0, 12.0, 18.0));
            report_alone(&union(&[&rod(Vec2::ZERO, [0.0, 10.0], stem), &cap]).unwrap())
        };
        assert_eq!(thin_legs(&mushroom(1.5)).len(), 0);
        assert_eq!(thin_legs(&mushroom(1.0)).len(), 1);
    }

    #[test]
    fn a_sitting_body_has_no_legs() {
        let report = report(&sitting());
        assert_eq!((report.passed, report.thinnest_leg), (true, None));
        assert!(report.findings.is_empty(), "{:?}", report.findings);
    }

    #[test]
    fn a_thin_handle_is_no_leg() {
        let grip = rod(Vec2::new(-32.0, 0.0), [10.0, 36.0], 0.8);
        let [low, high] = [10.0, 34.0].map(|z| block(vec3(-33.0, -2.0, z), vec3(-10.0, 2.0, z + 3.0)));
        let report = report(&union(&[&sitting(), &grip, &low, &high]).unwrap());
        assert_eq!((report.passed, report.thinnest_leg), (true, None), "{:?}", report.findings);
        assert!(matches!(report.findings[0].kind, FindingKind::ThinPart { .. }));
    }

    #[test]
    fn tells_how_far_it_can_be_tipped() {
        let topples = |body: &Mesh| {
            let mut findings = report_alone(body).findings.into_iter();
            findings.find_map(|it| match it.kind {
                FindingKind::Topples { degrees } => Some((it.severity, degrees)),
                _ => None,
            })
        };
        let board = |thickness: f32| {
            let half = vec3(10.0, thickness / 2.0, 20.0);
            let mut board = block(-half, half);
            board.transform(Affine3A::from_rotation_z(0.3));
            topples(&board)
        };
        assert_eq!(board(4.0), None);
        let (severity, degrees) = board(3.0).unwrap();
        assert!((degrees - (1.5_f32 / 20.0).atan().to_degrees()).abs() < 0.05, "{degrees}");
        assert_eq!(severity, Severity::Warning);

        let leaning = union(&[&rod(Vec2::ZERO, [0.0, 20.0], 4.0), &ball(vec3(8.0, 0.0, 20.0), 8.0)]).unwrap();
        assert!(matches!(topples(&leaning), Some((Severity::Fails, degrees)) if degrees < 0.0));
    }

    #[test]
    fn finds_what_is_hidden_inside() {
        // A tube with a lid at both ends and a slit all along its side.
        let tube = |slit: f32| {
            let body = difference(&rod(Vec2::ZERO, [0.0, 30.0], 8.0), &rod(Vec2::ZERO, [3.0, 27.0], 5.0));
            let slot = block(vec3(-slit / 2.0, 0.0, 5.0), vec3(slit / 2.0, 12.0, 25.0));
            let report = report_alone(&difference(&body.unwrap(), &slot).unwrap());
            report
                .findings
                .into_iter()
                .find(|finding| matches!(finding.kind, FindingKind::HiddenCavity { .. }))
        };
        let found = tube(1.0).expect("the space inside is closed to anything thicker than the slit");
        let FindingKind::HiddenCavity { volume } = found.kind else { unreachable!() };
        let inside = std::f64::consts::PI * 25.0 * 24.0;
        assert!((volume / inside - 1.0).abs() < 0.03, "{volume} instead of {inside} mm³");
        assert!(found.at.distance(vec3(0.0, 0.0, 15.0)) < 1.0);
        assert!(tube(4.0).is_none());
    }

    #[test]
    fn finds_parts_that_are_too_thin() {
        // A sheet stands on a block.
        let sheet = |length: f32, thickness: f32, top: f32| {
            let half = vec3(length, thickness, 0.0) / 2.0;
            let foot = block(vec3(-10.0, -10.0, 0.0), vec3(10.0, 10.0, 10.0));
            let sheet = block(Vec3::Z * 8.0 - half, Vec3::Z * top + half);
            report_alone(&union(&[&foot, &sheet]).unwrap())
        };
        assert!(sheet(16.0, 1.7, 25.0).findings.is_empty());
        assert_eq!(sheet(3.0, 0.8, 13.0).findings.len(), 1);
        let report = sheet(16.0, 0.8, 25.0);
        let [Finding { kind: FindingKind::ThinPart { length, wanted, .. }, severity, at, suggestion }] =
            &report.findings[..]
        else {
            panic!("{:?}", report.findings)
        };
        assert!(report.passed && *severity == Severity::Warning && *wanted == 1.2);
        assert!((14.0..17.0).contains(length), "{length}");
        assert!((11.0..25.0).contains(&at.z) && at.y.abs() < 0.4);
        let Some(Cure::Repair(Repair::Thicken { below_mm, .. })) = suggestion else {
            panic!("{suggestion:?}")
        };
        assert_eq!(*below_mm, Some(1.2));
    }

    #[test]
    fn a_figure_that_is_too_thin_as_a_whole_fails() {
        let sheet = |thickness: f32| report(&block(vec3(-8.0, 0.0, 0.0), vec3(8.0, thickness, 40.0)));
        assert!(sheet(2.0).passed);
        let report = sheet(0.8);
        assert!(!report.passed, "{:?}", report.findings);
    }
}
