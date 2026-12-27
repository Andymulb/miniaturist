mod name;

use std::{f32::consts::FRAC_PI_2, iter::once};

use miniaturist_geometry::{
    Bounds, Mesh,
    glam::{Vec2, Vec3, Vec3Swizzles},
};
use rayon::prelude::*;

use crate::{
    Base, BasePlan, BaseShape, FigureError, Limits, NamePlan,
    lettering::{self, ENDS, LONGEST_NAME, Lettering, Letters},
    section::Section,
    values::within,
};

pub use name::NameFit;
pub(crate) use name::fitting;

/// Letters this close to the figure can't be told from it, in mm.
const TOO_CLOSE: f32 = 0.3;

/// Base and letters as closed bodies.
pub(crate) struct Pedestal {
    pub base: Option<Mesh>,
    pub letters: Option<Mesh>,
}

/// Everything about a base and the name on it in numbers, for a figure that has its final size, tip and turn.
pub(crate) struct Layout {
    /// Upper side of the base in mm; 0 without one.
    pub top: f32,
    /// Moves the figure onto the base.
    pub shift: Vec3,
    pub base: Option<BasePlan>,
    pub name: Option<NamePlan>,
    /// The place of the name that is farthest beyond the flat top, and one that the figure stands on.
    pub over_edge: Vec2,
    pub covered: Vec2,
    /// How deep the figure stands in the base, in mm.
    sink: f32,
    plate: Option<(Plate, Under)>,
    letters: Option<Letters>,
}

/// Leads from a plate, whose front is the side of the name, to the finished figure.
#[derive(Clone, Copy)]
struct Under {
    /// Where the middle between the feet lies on it, seen from above.
    middle: Vec2,
    /// The side of the name in quarter turns: 0 for the front, 1 for the right.
    quarter: i32,
}

/// The sole of a figure beyond the flat top of its base.
pub(crate) struct Beside {
    /// How far each foot reaches over it, in mm.
    pub feet: Vec<f32>,
    /// How far the underside does, where there is no foot.
    pub underside: f32,
    /// The place that reaches farthest over it.
    pub at: Vec3,
}

/// Works out base and name for a figure in mm. The figure stays where it is, seen from above, so that another base doesn't
/// move every place on it.
pub(crate) fn layout(figure: &Mesh, base: &Base, limits: &Limits) -> Result<Layout, FigureError> {
    let bounds = figure.bounds().ok_or_else(|| FigureError::Model("nothing is left of it".into()))?;
    let (top, sink) = if base.shape == BaseShape::None { (0.0, 0.0) } else { (base.height_mm, base.sink_mm) };
    // Everything close to the base: the paws of a standing animal, the whole underside of a lying one. So the base also
    // reaches under a paw that is a little raised.
    let low = bounds.min.z + sink + CLOSE * bounds.size().z;
    let feet: Vec<Vec3> = figure.positions.iter().copied().filter(|p| p.z < low).collect();
    let footprint = Bounds::of(&feet).unwrap_or(bounds);
    let middle = footprint.center().xy();
    let shift = Vec3::Z * (top - sink - bounds.min.z);
    let nowhere = Vec2::ZERO;
    if base.shape == BaseShape::None {
        let (over_edge, covered) = (nowhere, nowhere);
        return Ok(Layout {
            top,
            shift,
            base: None,
            name: None,
            over_edge,
            covered,
            sink,
            plate: None,
            letters: None,
        });
    }
    let feet: Vec<Vec2> = feet.iter().map(|p| p.xy() - middle).collect();
    let soles = Soles { size: bounds.size(), feet: &feet, reach: footprint.size().xy() / 2.0 };
    let mut lettering = Lettering::new(base, limits)?;
    let quarter = if lettering.is_some() { side_of_name(base, &soles) } else { 0 };
    let mut plate = plate_for(base, &soles, lettering.as_ref(), quarter);
    if let Some(small) =
        lettering.as_ref().filter(|_| base.name_at_mm.is_none()).and_then(|it| it.smaller(&plate))
    {
        plate = plate_for(base, &soles, Some(&small), quarter);
        lettering = Some(small);
    }
    let under = Under { middle: middle + Vec2::from(base.move_mm), quarter };
    let plan = BasePlan {
        length: 2.0 * under.swapped(plate.half).x,
        width: 2.0 * under.swapped(plate.half).y,
        thickness: top,
        middle: under.place(plate.middle),
        // Every fifth degree is enough to draw it.
        rim: plate.rim(0.0).into_iter().step_by(5).map(|p| under.place(p)).collect(),
    };
    let mut made = Layout {
        top,
        shift,
        base: Some(plan),
        name: None,
        over_edge: nowhere,
        covered: nowhere,
        sink,
        plate: Some((plate, under)),
        letters: None,
    };
    if let Some(lettering) = lettering {
        made.write(&lettering, figure, base, limits)?;
    }
    Ok(made)
}

/// The side of the base on which the name stands: where somebody wants it, or in front. A base that is clearly deeper than
/// long has more room on its right.
fn side_of_name(base: &Base, soles: &Soles) -> i32 {
    /// Chosen by eye.
    const DEEP: f32 = 1.25;
    if let Some(turn) = base.name_turn {
        return (turn / 90.0).round() as i32;
    }
    let half = Plate::new(base, &soles.seen_from(0), 0.0, 0).half;
    i32::from(base.name_at_mm.is_none() && half.y > DEEP * half.x)
}

/// The plate for a figure. One whose size nobody has set grows until letters fit whose size somebody has set.
fn plate_for(base: &Base, soles: &Soles, lettering: Option<&Lettering>, quarter: i32) -> Plate {
    /// Longer ones can't be printed, in mm. Then the letters reach over the edge.
    const LONGEST: f32 = 500.0;
    let feet = soles.seen_from(quarter);
    // Letters look right if they are up to an eighth of the figure high. Chosen by eye.
    let mut strip = if lettering.is_some() { 0.13 * soles.size.z + 2.0 } else { 0.0 };
    let needs = lettering.filter(|_| base.name_at_mm.is_none()).and_then(Lettering::needs);
    let [length, width] = base.sizes(quarter);
    let make = |strip: f32| {
        let mut plate = Plate::new(base, &feet, strip, quarter);
        if let Some(needs) = needs.filter(|_| length.is_none()) {
            plate.half.x = plate.half.x.max(needs.x.min(LONGEST) / 2.0);
            if base.shape == BaseShape::Round {
                plate.half = Vec2::splat(plate.half.max_element());
            }
        }
        plate
    };
    let (Some(needs), None, Some(lettering)) = (needs, width, lettering) else { return make(strip) };
    strip = strip.max(needs.y);
    let mut plate = make(strip);
    while lettering.lacks(&plate) > 0.0 && plate.half.y < LONGEST / 2.0 {
        strip += 0.5;
        plate = make(strip);
    }
    plate
}

impl Layout {
    /// Puts the name on the base.
    fn write(
        &mut self,
        lettering: &Lettering,
        figure: &Mesh,
        base: &Base,
        limits: &Limits,
    ) -> Result<(), FigureError> {
        let Some((plate, under)) = &self.plate else { return Ok(()) };
        let turn = base.name_turn.unwrap_or(90.0 * under.quarter as f32);
        let at = base.name_at_mm.map(|at| plate.middle + quarter_turns(at.into(), -under.quarter));
        let letters = lettering.on(plate, turn - 90.0 * under.quarter as f32, at, base.relief_mm);
        if letters.over > 0.0 && base.is_automatic() && base.has_automatic_name() {
            return Err(FigureError::NoRoomForName);
        }
        let corners = letters.corners.map(|corner| under.place(corner));
        let relief = base.relief_mm.unwrap_or(limits.letter_height);
        let sections = self.sections(figure, relief);
        let on_top = letters.places.par_iter().filter(|&&place| plate.beyond(place, 0.0) == 0.0);
        let is_covered = |place: &Vec2| sections.iter().any(|section| section.is_near(*place, TOO_CLOSE));
        let covered = on_top.map(|&place| under.place(place)).find_first(is_covered);
        self.name = Some(NamePlan {
            letter: letters.letter,
            smallest: letters.smallest,
            length: corners[0].distance(corners[1]),
            relief,
            turn,
            at: (corners[0] + corners[2]) / 2.0 - under.place(plate.middle),
            corners,
            over: letters.over,
            is_covered: covered.is_some(),
        });
        self.covered = covered.unwrap_or_default();
        self.over_edge = under.place(letters.over_edge);
        self.letters = Some(letters);
        Ok(())
    }

    /// How far the sole of the figure reaches beyond the flat top. `feet` has the place and the width of each foot that
    /// stands, in mm. An error if nothing of it is on the base.
    pub fn beside(&self, figure: &Mesh, feet: &[(Vec2, f32)], is_flat: bool) -> Result<Beside, FigureError> {
        let mut beside = Beside { feet: vec![0.0; feet.len()], underside: 0.0, at: Vec3::ZERO };
        let Some((plate, under)) = &self.plate else { return Ok(beside) };
        let floor = self.top - self.sink - self.shift.z;
        let sole = figure.positions.iter().filter(|point| point.z < floor + self.sink);
        let mut farthest = 0.0;
        for point in sole {
            let over = plate.beyond(under.on_plate(point.xy()), Plate::ROUNDING);
            if over == 0.0 {
                continue;
            }
            let distance = |foot: &(Vec2, f32)| foot.0.distance(point.xy());
            let nearest = (0..feet.len()).min_by(|&a, &b| distance(&feet[a]).total_cmp(&distance(&feet[b])));
            // Beside a sitting figure's paws, there is its underside too.
            let foot = nearest.filter(|&foot| !is_flat || distance(&feet[foot]) < 1.2 * feet[foot].1 + 1.0);
            let reach = foot.map_or(&mut beside.underside, |foot| &mut beside.feet[foot]);
            *reach = reach.max(over);
            if over > farthest {
                (farthest, beside.at) = (over, *point + self.shift);
            }
        }
        let is_on_base = |place: Vec2| plate.beyond(under.on_plate(place), 0.0) == 0.0;
        let section = Section::of(figure, floor + self.sink - 0.01);
        if !section.reaches(under.place(plate.middle), is_on_base) {
            return Err(FigureError::OffBase);
        }
        Ok(beside)
    }

    /// How far a place reaches beyond the flat top, seen from above.
    pub fn beyond(&self, place: Vec2) -> f32 {
        self.plate.as_ref().map_or(0.0, |(plate, under)| plate.beyond(under.on_plate(place), Plate::ROUNDING))
    }

    /// Makes the bodies.
    pub fn build(&self) -> Pedestal {
        let Some((plate, under)) = &self.plate else { return Pedestal { base: None, letters: None } };
        let in_place = |mut body: Mesh| {
            body.positions.par_iter_mut().for_each(|p| *p = under.place(p.xy()).extend(p.z));
            body
        };
        let letters = self.letters.as_ref().and_then(Letters::build);
        Pedestal { base: Some(in_place(plate.solid())), letters: letters.map(in_place) }
    }
}

impl Under {
    /// From the plate to the finished figure.
    fn place(self, on_plate: Vec2) -> Vec2 {
        quarter_turns(on_plate, self.quarter) + self.middle
    }

    fn on_plate(self, place: Vec2) -> Vec2 {
        quarter_turns(place - self.middle, -self.quarter)
    }

    /// Lengths on the plate as the viewer sees them.
    fn swapped(self, size: Vec2) -> Vec2 {
        quarter_turns(size, self.quarter).abs()
    }
}

/// Turns something counter-clockwise by whole quarters, without any rounding.
fn quarter_turns(v: Vec2, quarters: i32) -> Vec2 {
    match quarters.rem_euclid(4) {
        0 => v,
        1 => Vec2::new(-v.y, v.x),
        2 => -v,
        _ => Vec2::new(v.y, -v.x),
    }
}

/// Where a figure stands, with the middle between its feet at x = y = 0. All lengths in mm.
struct Soles<'a> {
    /// Size of the whole figure.
    size: Vec3,
    /// Everything that is close to the base.
    feet: &'a [Vec2],
    /// They reach from `-reach` to `reach`.
    reach: Vec2,
}

/// The same from one side: that one is in front.
struct SeenFrom {
    size: Vec3,
    feet: Vec<Vec2>,
    reach: Vec2,
}

impl Soles<'_> {
    fn seen_from(&self, quarter: i32) -> SeenFrom {
        let turned = |v: Vec2| quarter_turns(v, -quarter);
        SeenFrom {
            size: turned(self.size.xy()).abs().extend(self.size.z),
            feet: self.feet.iter().map(|&foot| turned(foot)).collect(),
            reach: turned(self.reach).abs(),
        }
    }
}

impl Base {
    /// Its length and width if somebody has set them, seen from the side of the name.
    fn sizes(&self, quarter: i32) -> [Option<f32>; 2] {
        match self.shape {
            BaseShape::Round => [self.length_mm; 2],
            _ if quarter % 2 == 0 => [self.length_mm, self.width_mm],
            _ => [self.width_mm, self.length_mm],
        }
    }
}

/// What ends less than this above the base is close to it, as part of the figure's height.
const CLOSE: f32 = 0.05;

/// How deep a figure of a height can stand in a base, in mm: from the first to the second number.
pub(crate) fn sinks(base: &Base, figure_mm: f32) -> [f32; 2] {
    // Even a figure that was cut flat halfway up stands out of it.
    [0.3, (base.height_mm - 0.5).min(0.25 * figure_mm)]
}

/// Refuses values that don't make a base for a figure of a height in mm.
pub(crate) fn check(base: &Base, figure_mm: f32, limits: &Limits) -> Result<(), FigureError> {
    if base.shape == BaseShape::None {
        // The name waits for the next base.
        return Ok(());
    }
    within("height_mm", "The height of the base", base.height_mm, 1.0, 50.0, " mm")?;
    // The rounded edge takes some of the margin.
    within("margin_mm", "The distance to the rim", base.margin_mm, 1.2, 50.0, " mm")?;
    let [least, most] = sinks(base, figure_mm);
    within("sink_mm", "The depth of the figure in the base", base.sink_mm, least, most, " mm")?;
    for (name, what, size) in [
        ("length_mm", "The length of the base", base.length_mm),
        ("width_mm", "The width of the base", base.width_mm),
    ] {
        within(name, what, size.unwrap_or(10.0), 10.0, 500.0, " mm")?;
    }
    let places = [("move_mm", base.move_mm), ("name_at_mm", base.name_at_mm.unwrap_or_default())];
    for (name, value) in places.into_iter().flat_map(|(name, at)| at.map(|value| (name, value))) {
        within(name, "A distance from the middle", value, -250.0, 250.0, " mm")?;
    }
    within("name_turn", "The turn of the name", base.name_turn.unwrap_or(0.0), -180.0, 180.0, " degrees")?;
    within("relief_mm", "The height of the relief", base.relief_mm.unwrap_or(1.0), 0.4, 3.0, " mm")?;
    if base.name.is_empty() { Ok(()) } else { lettering::check(base, limits) }
}

/// The base, with the feet of the figure around x = y = 0. All lengths in mm.
pub(crate) struct Plate {
    /// Upper side.
    pub top: f32,
    /// Depth of the strip in front that is there for the name.
    pub strip: f32,
    /// Where the feet begin, seen from the front.
    pub feet: f32,
    middle: Vec2,
    /// Half of the length and half of the depth.
    half: Vec2,
    /// Radius of the corners; none for an oval.
    corner: Option<f32>,
}

impl Plate {
    /// Radius of the rounded upper edge.
    pub const ROUNDING: f32 = 0.7;

    /// Base for a figure that is seen from the side of the name, with a strip of some depth for that name.
    fn new(base: &Base, seen: &SeenFrom, strip: f32, quarter: i32) -> Self {
        let &SeenFrom { size, ref feet, reach } = seen;
        let middle = Vec2::new(0.0, -strip / 2.0);
        let mut half = reach + base.margin_mm;
        // At least 80 % of the figure's length, so that it doesn't tip over.
        let long = if size.x >= size.y { 0 } else { 1 };
        half[long] = half[long].max(0.4 * size[long]);
        half.y += strip / 2.0;
        if base.shape == BaseShape::Round {
            half = Vec2::splat(half.max_element());
        }
        let corner = (base.shape == BaseShape::Rectangle).then_some(base.margin_mm.min(4.0));
        if corner.is_none() {
            // An oval cuts the corners: it grows until every foot is inside. With the full margin there, it
            // would get much larger.
            let inner = half - 0.6 * base.margin_mm;
            half *= feet.iter().map(|&foot| ((foot - middle) / inner).length()).fold(1.0, f32::max);
        }
        let [length, width] = base.sizes(quarter);
        half.x = length.map_or(half.x, |length| length / 2.0);
        half.y = width.map_or(half.y, |width| width / 2.0);
        // If the base is moved to one side, the feet are farther on the other one.
        let moved = quarter_turns(base.move_mm.into(), -quarter);
        Self { top: base.height_mm, strip, feet: -reach.y - moved.y, middle, half, corner }
    }

    /// How far a place lies beyond the rim, moved `inset` mm inwards. 0 inside.
    pub fn beyond(&self, place: Vec2, inset: f32) -> f32 {
        let (place, half) = ((place - self.middle).abs(), self.half - inset);
        match self.corner {
            Some(corner) => {
                let radius = corner - inset;
                ((place - (half - radius)).max(Vec2::ZERO).length() - radius).max(0.0)
            }
            None => {
                let share = (place / half).length();
                // Towards the middle. On a long oval, the shortest way out is a little shorter.
                if share <= 1.0 { 0.0 } else { place.length() * (1.0 - share.recip()) }
            }
        }
    }

    /// Longest name that looks right on this base: a little more than half of its length, with 6 mm of room at both ends.
    /// Chosen by eye.
    pub fn name_length(&self) -> f32 {
        (2.0 * LONGEST_NAME * self.half.x).min(2.0 * self.half.x - 2.0 * ENDS)
    }

    /// Y of the front rim at `x`, `inset` mm inside of it. Infinite where there is no front: at the corners of a
    /// rectangle and beyond the ends.
    pub fn front(&self, x: f32, inset: f32) -> f32 {
        let half = self.half - inset;
        let bow = match self.corner {
            Some(corner) if x.abs() <= self.half.x - corner => 1.0,
            None if x.abs() < half.x => (1.0 - (x / half.x).powi(2)).sqrt(),
            _ => return f32::INFINITY,
        };
        self.middle.y - half.y * bow
    }

    /// The rim, counter-clockwise, `inset` mm inside of it. The steps of one degree are too fine to show on a print.
    pub fn rim(&self, inset: f32) -> Vec<Vec2> {
        let half = self.half - inset;
        let direction = |degrees: u32| Vec2::from_angle((degrees as f32).to_radians());
        let Some(corner) = self.corner else {
            return (0..360).map(|i| self.middle + half * direction(i)).collect();
        };
        let radius = corner - inset;
        [(1.0, 1.0, 0), (-1.0, 1.0, 90), (-1.0, -1.0, 180), (1.0, -1.0, 270)]
            .into_iter()
            .flat_map(|(x, y, from)| {
                let center = self.middle + (half - radius) * Vec2::new(x, y);
                (from..=from + 90).map(move |degrees| center + radius * direction(degrees))
            })
            .collect()
    }

    /// The closed body: rims on top of each other, with a lid at both ends.
    fn solid(&self) -> Mesh {
        let rounding = (0..=8).map(|i| {
            let (sin, cos) = (i as f32 / 8.0 * FRAC_PI_2).sin_cos();
            (Self::ROUNDING * (1.0 - cos), self.top - Self::ROUNDING * (1.0 - sin))
        });
        let rims: Vec<Vec<Vec3>> = once((0.0, 0.0))
            .chain(rounding)
            .map(|(inset, z)| self.rim(inset).iter().map(|p| p.extend(z)).collect())
            .collect();
        let around = rims[0].len() as u32;
        let mut positions = rims.concat();
        let last = positions.len() as u32 - around;
        let (floor, lid) = (positions.len() as u32, positions.len() as u32 + 1);
        positions.extend([self.middle.extend(0.0), self.middle.extend(self.top)]);
        let mut triangles = Vec::new();
        for i in 0..around {
            let next = (i + 1) % around;
            triangles.extend([[floor, next, i], [lid, last + i, last + next]]);
            for ring in (0..last).step_by(around as usize) {
                let (a, b, c, d) = (ring + i, ring + next, ring + around + next, ring + around + i);
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        Mesh::new(positions, triangles)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use miniaturist_geometry::glam::Affine3A;

    use super::*;
    use crate::{
        Font, Method,
        shapes::{LEGS, on_legs},
    };

    /// Middle of the paws of [`animal`].
    pub(crate) const FEET_AT: Vec3 = Vec3::new(3.0, -7.0, 0.0);

    /// The points of a made-up animal of this length, width and height in mm: four paws and four corners of its back.
    pub(crate) fn animal(length: f32, width: f32, height: f32) -> Mesh {
        let size = Vec3::new(length, width, height);
        let points = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .into_iter()
            .flat_map(|(x, y)| [Vec3::new(0.4 * x, 0.4 * y, 0.0), Vec3::new(0.5 * x, 0.5 * y, 1.0)])
            .map(|p| p * size + FEET_AT);
        Mesh::new(points.collect(), Vec::new())
    }

    /// Smallest distance between some places and the edge of the base's flat top. Negative if one is outside.
    pub(crate) fn to_edge(base: &Mesh, places: &[Vec3]) -> f32 {
        let top = base.bounds().unwrap().max.z;
        let flat: Vec<Vec3> = base.positions.iter().copied().filter(|p| p.z == top).collect();
        let reach = |points: &[Vec3], to: Vec3| points.iter().map(|p| p.dot(to)).fold(f32::MIN, f32::max);
        (0..360)
            .map(|degrees| Vec2::from_angle((degrees as f32).to_radians()).extend(0.0))
            .map(|outwards| reach(&flat, outwards) - reach(places, outwards))
            .fold(f32::MAX, f32::min)
    }

    fn base(shape: BaseShape, name: &str) -> Base {
        Base { shape, name: name.into(), font: Font::Sans, ..Base::default() }
    }

    /// A finished base.
    pub(crate) struct Made {
        pub base: Option<Mesh>,
        pub letters: Option<Mesh>,
        pub layout: Layout,
    }

    pub(crate) fn pedestal(figure: &Mesh, base: &Base, limits: &Limits) -> Result<Made, FigureError> {
        let layout = layout(figure, base, limits)?;
        let Pedestal { base, letters } = layout.build();
        Ok(Made { base, letters, layout })
    }

    fn make(figure: &Mesh, base: &Base) -> Result<Made, FigureError> {
        pedestal(figure, base, &Method::Filament04.limits())
    }

    #[test]
    fn bases_are_closed_and_carry_every_paw() {
        let snake = animal(300.0, 8.0, 30.0);
        for figure in [animal(65.0, 22.0, 70.0), animal(22.0, 65.0, 70.0), snake, animal(9.0, 9.0, 40.0)] {
            for shape in [BaseShape::Oval, BaseShape::Round, BaseShape::Rectangle] {
                for (name, margin_mm) in [("", 5.0), ("", 1.2), ("Mo", 5.0)] {
                    let made = make(&figure, &Base { margin_mm, ..base(shape, name) }).unwrap();
                    let body = made.base.unwrap();
                    assert!(body.surface().is_closed(), "{shape:?}: {:?}", body.surface());
                    assert!(body.volume() > 0.0);
                    let bounds = body.bounds().unwrap();
                    assert_eq!((bounds.min.z, bounds.max.z, made.layout.top), (0.0, 4.0, 4.0));
                    let paws = figure.positions.iter().filter(|p| p.z == 0.0).map(|&p| p + made.layout.shift);
                    let distance = to_edge(&body, &paws.collect::<Vec<_>>());
                    assert!(distance > 0.0, "{shape:?} {name:?} {margin_mm}: {distance}");
                }
            }
        }
    }

    #[test]
    fn size_follows_footprint_length_and_name() {
        let size =
            |figure: Mesh, base: Base| make(&figure, &base).unwrap().base.unwrap().bounds().unwrap().size();
        let near = |size: Vec3, x: f32, y: f32| {
            assert!((size.xy() - Vec2::new(x, y)).abs().max_element() < 0.02, "{size} instead of {x} x {y}");
        };
        // 5 mm around the paws, and 0.13 x 70 + 2 mm for the name.
        near(size(animal(65.0, 22.5, 70.0), base(BaseShape::Rectangle, "")), 62.0, 28.0);
        near(size(animal(65.0, 22.5, 70.0), base(BaseShape::Rectangle, "Mo")), 62.0, 39.1);
        // The oval grows until the paws at the back are inside.
        near(size(animal(65.0, 22.5, 70.0), base(BaseShape::Oval, "Mo")), 79.28, 50.0);
        // 80 % of the length, whatever the direction, if the paws stand close together.
        let mut dancer = animal(10.0, 10.0, 70.0);
        dancer.positions.extend([Vec3::new(-50.0, 0.0, 60.0), Vec3::new(50.0, 0.0, 60.0)]);
        near(size(dancer.clone(), base(BaseShape::Oval, "")), 80.0, 18.0);
        dancer.positions.iter_mut().for_each(|p| *p = p.yxz());
        near(size(dancer, base(BaseShape::Oval, "")), 18.0, 80.0);
    }

    #[test]
    fn the_upper_edge_is_round() {
        let body = make(&animal(65.0, 22.0, 70.0), &base(BaseShape::Rectangle, "")).unwrap().base.unwrap();
        let level = |from: f32| {
            let points: Vec<Vec3> = body.positions.iter().copied().filter(|p| p.z >= from).collect();
            Bounds::of(&points).unwrap().size()
        };
        assert!((level(0.0) - level(4.0) - Vec3::new(1.4, 1.4, 4.0)).length() < 1e-3);
        assert_eq!(level(0.0).xy(), level(3.3).xy());
    }

    #[test]
    fn the_figure_stands_in_the_middle_and_a_little_inside() {
        let mut figure = animal(65.0, 22.0, 70.0);
        // Head and tail stick out, but only the paws count.
        figure.positions.extend([Vec3::new(60.0, 0.0, 60.0), Vec3::new(-60.0, 0.0, 6.0)]);
        let sunk = make(&figure, &base(BaseShape::Oval, "")).unwrap();
        assert_eq!(sunk.layout.shift, Vec3::Z * 3.0);
        let middle = sunk.base.unwrap().bounds().unwrap().center();
        assert!(middle.distance(FEET_AT.with_z(2.0)) < 1e-4, "{middle}");
        let floor = make(&figure, &base(BaseShape::None, "")).unwrap();
        assert_eq!((floor.layout.shift, floor.layout.top), (Vec3::ZERO, 0.0));
        assert!(floor.base.is_none() && floor.letters.is_none());
        // A name waits for the next base.
        let named = base(BaseShape::None, "Mo");
        check(&named, 70.0, &Method::Filament04.limits()).unwrap();
        assert!(make(&figure, &named).unwrap().letters.is_none());
        // The base also reaches under a paw that is raised by 4 mm.
        let paw = FEET_AT + Vec3::new(45.0, 0.0, 4.0);
        figure.positions.push(paw);
        let rim = make(&figure, &base(BaseShape::Oval, "")).unwrap().base.unwrap().bounds().unwrap();
        assert!(rim.max.x > paw.x + 2.0, "{rim:?}");
    }

    #[test]
    fn a_base_is_as_large_as_somebody_wants_and_where() {
        let figure = animal(65.0, 22.0, 70.0);
        for shape in [BaseShape::Oval, BaseShape::Round, BaseShape::Rectangle] {
            let automatic = make(&figure, &base(shape, "Mo")).unwrap().layout.base.unwrap();
            let set = Base { length_mm: Some(120.0), width_mm: Some(50.0), ..base(shape, "Mo") };
            for (move_mm, turn) in [([0.0, 0.0], None), ([7.0, -4.0], None), ([7.0, -4.0], Some(90.0))] {
                let made = make(&figure, &Base { move_mm, name_turn: turn, ..set.clone() }).unwrap();
                let (body, plan) = (made.base.unwrap(), made.layout.base.unwrap());
                assert!(body.surface().is_closed() && made.letters.unwrap().surface().is_closed());
                let bounds = body.bounds().unwrap();
                let width = if shape == BaseShape::Round { 120.0 } else { 50.0 };
                let size = Vec3::new(120.0, width, 4.0);
                assert!((bounds.size() - size).length() < 0.05, "{shape:?} {bounds:?}");
                assert!((Vec3::new(plan.length, plan.width, plan.thickness) - size).length() < 1e-3);
                assert!(plan.middle.distance(bounds.center().xy()) < 0.05, "{plan:?}");
                let rim = Bounds::of(&plan.rim.iter().map(|p| p.extend(0.0)).collect::<Vec<_>>()).unwrap();
                assert!((rim.size().xy() - size.xy()).length() < 0.3, "{plan:?}");
                // It grows evenly to all sides, and is moved from the place where it would be.
                if turn.is_none() {
                    let moved = plan.middle - automatic.middle;
                    assert!(moved.distance(move_mm.into()) < 1e-3, "{moved}");
                }
            }
            // The other side stays automatic.
            let long = Base { length_mm: Some(150.0), ..base(shape, "Mo") };
            let plan = make(&figure, &long).unwrap().layout.base.unwrap();
            let width = if shape == BaseShape::Round { 150.0 } else { automatic.width };
            assert!((plan.length - 150.0).abs() < 1e-3 && (plan.width - width).abs() < 1e-3, "{plan:?}");
        }
    }

    /// How far the feet of a figure, and the soles between them, reach over the edge.
    fn beside(figure: &Mesh, base: &Base, is_flat: bool) -> Result<Beside, FigureError> {
        let feet: Vec<(Vec2, f32)> = if is_flat { vec![] } else { LEGS.map(|leg| (leg, 4.0)).to_vec() };
        layout(figure, base, &Method::Filament04.limits())?.beside(figure, &feet, is_flat)
    }

    #[test]
    fn feet_beside_the_base_are_noticed() {
        let table = on_legs(&LEGS.map(|leg| (leg, 0.0)));
        for shape in [BaseShape::Oval, BaseShape::Round, BaseShape::Rectangle, BaseShape::None] {
            for turn in [0.0f32, 30.0, 90.0] {
                let mut figure = table.clone();
                figure.transform(Affine3A::from_rotation_z(turn.to_radians()));
                let beside = beside(&figure, &base(shape, ""), true).unwrap();
                assert_eq!(beside.underside, 0.0, "{shape:?} {turn}");
            }
        }
        // The legs at x = -22 are 4 mm wide, and the flat top ends 0.7 mm inside of the rim at -1 + 9 - 36 / 2.
        let short = Base {
            length_mm: Some(36.0),
            width_mm: Some(60.0),
            move_mm: [9.0, 0.0],
            ..base(BaseShape::Rectangle, "")
        };
        let over = beside(&table, &short, false).unwrap();
        let edge = -1.0 + 9.0 - 18.0 + 0.7;
        assert!((over.feet[0] - (edge + 26.0)).abs() < 0.1, "{:?}", over.feet);
        assert!(
            (over.feet[1] - (edge + 26.0)).abs() < 0.1 && over.feet[2..] == [0.0, 0.0],
            "{:?}",
            over.feet
        );
        assert!(over.at.x < -25.0 && (3.0..=4.0).contains(&over.at.z), "{}", over.at);
        let flat = beside(&table, &short, true).unwrap();
        assert!((flat.underside - over.feet[0]).abs() < 1e-3);
        // Nothing carries the figure.
        let away = Base { length_mm: Some(10.0), width_mm: Some(10.0), ..base(BaseShape::Rectangle, "") };
        assert!(matches!(beside(&table, &away, false), Err(FigureError::OffBase)));
    }

    /// A figure that is much longer from front to back.
    fn deep() -> Mesh {
        let mut figure = on_legs(&LEGS.map(|leg| (leg, 0.0)));
        figure.transform(Affine3A::from_rotation_z(FRAC_PI_2));
        figure
    }

    #[test]
    fn the_name_runs_along_the_long_side() {
        let upright = on_legs(&LEGS.map(|leg| (leg, 0.0)));
        for shape in [BaseShape::Oval, BaseShape::Rectangle, BaseShape::Round] {
            for (figure, turn) in [(&upright, 0.0), (&deep(), 90.0)] {
                let turn = if shape == BaseShape::Round { 0.0 } else { turn };
                let name = make(figure, &base(shape, "Luna")).unwrap().layout.name.unwrap();
                assert_eq!((name.turn, name.over, name.is_covered), (turn, 0.0, false), "{shape:?}");
            }
        }
        // Both look the same, only from another side.
        let [a, b] = [&upright, &deep()].map(|figure| {
            let mut letters = make(figure, &base(BaseShape::Oval, "Luna")).unwrap().letters.unwrap();
            if std::ptr::eq(figure, &upright) {
                letters.transform(Affine3A::from_rotation_z(FRAC_PI_2));
            }
            letters.bounds().unwrap()
        });
        assert!(a.min.distance(b.min) < 0.02 && a.max.distance(b.max) < 0.02, "{a:?} {b:?}");
    }

    #[test]
    fn a_name_goes_where_somebody_wants_it() {
        let figure = on_legs(&LEGS.map(|leg| (leg, 0.0)));
        for turn in [0.0f32, 90.0, 180.0, -90.0] {
            let wanted = Base { name_turn: Some(turn), ..base(BaseShape::Oval, "Mo") };
            let made = make(&figure, &wanted).unwrap();
            let name = made.layout.name.unwrap();
            assert_eq!((name.turn, name.over, name.is_covered), (turn, 0.0, false));
            // Whoever reads it has its lower edge in front of them, and it stands at that edge of the base.
            let down = Vec2::from_angle(turn.to_radians()).rotate(Vec2::NEG_Y);
            assert!((name.corners[0] - name.corners[3]).normalize().distance(down) < 1e-3, "{name:?}");
            assert!(name.at.normalize().distance(down) < 1e-3, "{name:?}");
            assert!(made.letters.unwrap().surface().is_closed());
        }
        let at = |at: [f32; 2], turn: Option<f32>| {
            let wanted = Base {
                name_at_mm: Some(at),
                name_turn: turn,
                length_mm: Some(120.0),
                width_mm: Some(80.0),
                ..base(BaseShape::Rectangle, "Mo")
            };
            make(&figure, &wanted).unwrap()
        };
        let made = at([5.0, -28.0], Some(30.0));
        let name = made.layout.name.unwrap();
        assert!(name.at.distance(Vec2::new(5.0, -28.0)) < 1e-3 && name.over == 0.0, "{name:?}");
        let along = name.corners[1] - name.corners[0];
        assert!(
            (along.to_angle().to_degrees() - 30.0).abs() < 0.01
                && (along.length() - name.length).abs() < 1e-3
        );
        // Without a direction it reads from the front.
        assert_eq!(at([5.0, -28.0], None).layout.name.unwrap().turn, 0.0);

        // Beyond the edge it is cut, and what is left is whole.
        let made = at([60.0, -28.0], Some(30.0));
        let (letters, name) = (made.letters.unwrap(), made.layout.name.unwrap());
        assert!(letters.surface().is_closed() && letters.volume() > 0.0);
        let edge = to_edge(&made.base.unwrap(), &letters.positions);
        assert!((0.0..0.2).contains(&edge), "{edge}");
        let farthest = name.corners.iter().map(|corner| corner.x).fold(f32::MIN, f32::max);
        let middle = made.layout.base.unwrap().middle;
        assert!((name.over - (farthest - middle.x - 59.3)).abs() < 2.5, "{name:?}");
        assert!(at([200.0, 0.0], None).letters.is_none());

        // Under a foot, and between the feet.
        let is_covered = |place| at(place, None).layout.name.unwrap().is_covered;
        assert_eq!([[-20.0, -8.0], [0.0, 0.0]].map(is_covered), [true, false]);
    }

    #[test]
    fn a_base_grows_for_letters_that_somebody_wants_larger() {
        for figure in [on_legs(&LEGS.map(|leg| (leg, 0.0))), deep()] {
            for shape in [BaseShape::Oval, BaseShape::Round, BaseShape::Rectangle] {
                for letter in [5.0, 14.0, 30.0] {
                    let set = Base { letter_mm: Some(letter), ..base(shape, "Bella") };
                    let made = make(&figure, &set).unwrap();
                    let name = made.layout.name.unwrap();
                    assert!((name.letter - letter).abs() < 1e-3);
                    assert_eq!((name.over, name.is_covered), (0.0, false), "{shape:?} {letter}: {name:?}");
                }
            }
        }
        // On a base that is too small, the letters are as small as can be printed, and are told to be over the edge.
        let figure = on_legs(&LEGS.map(|leg| (leg, 0.0)));
        let small =
            Base { length_mm: Some(20.0), name_turn: Some(0.0), ..base(BaseShape::Oval, "Maximilian") };
        let name = make(&figure, &small).unwrap().layout.name.unwrap();
        assert!((name.letter - name.smallest).abs() < 1e-3 && name.over > 1.0, "{name:?}");
    }

    #[test]
    fn as_little_as_possible_makes_a_name_fit() {
        let figure = on_legs(&LEGS.map(|leg| (leg, 0.0)));
        let limits = Method::Filament04.limits();
        let set = Base {
            length_mm: Some(120.0),
            width_mm: Some(80.0),
            letter_mm: Some(8.0),
            name_turn: Some(20.0),
            ..base(BaseShape::Rectangle, "Bella")
        };
        let fit = |base: &Base| {
            let made = layout(&figure, base, &limits).unwrap();
            let name = made.name.clone().unwrap();
            assert!(name.is_over() || name.is_covered, "{name:?}");
            let fit = fitting(&made, &figure, base, &limits);
            let mut base = base.clone();
            fit.apply(&mut base);
            let name = layout(&figure, &base, &limits).unwrap().name.unwrap();
            assert!(!name.is_over() && !name.is_covered, "{fit:?}: {name:?}");
            fit
        };
        // Over the edge, and on a foot. Size and direction stay.
        for at in [[0.0, -36.0], [-20.0, -8.0]] {
            let fit = fit(&Base { name_at_mm: Some(at), ..set.clone() });
            assert_eq!((fit.letter_mm, fit.name_turn), (Some(8.0), Some(20.0)));
            let moved = Vec2::from(fit.name_at_mm.unwrap()).distance(at.into());
            assert!((0.5..20.0).contains(&moved), "{fit:?}");
        }
        // It is too long for this direction, and then for every one.
        let narrow =
            Base { width_mm: Some(44.0), name_turn: Some(90.0), name_at_mm: Some([0.0, 0.0]), ..set };
        let turned = fit(&Base { letter_mm: Some(16.0), ..narrow.clone() });
        assert_eq!((turned.letter_mm, turned.name_turn, turned.name_at_mm), (None, None, None));
        let large = Base { length_mm: None, width_mm: None, letter_mm: Some(16.0), ..narrow };
        assert_eq!(fit(&large), NameFit { letter_mm: Some(16.0), ..NameFit::default() });
    }

    #[test]
    fn impossible_values_are_refused() {
        let refused = |base: Base, hint: &str| {
            let error = check(&base, 12.0, &Method::Filament04.limits()).expect_err(hint).to_string();
            assert!(error.contains(hint), "{error}");
        };
        let oval = base(BaseShape::Oval, "");
        refused(Base { height_mm: f32::NAN, ..oval.clone() }, "height");
        refused(Base { height_mm: 1e9, ..oval.clone() }, "height");
        refused(Base { margin_mm: 1.0, ..oval.clone() }, "rim");
        refused(Base { height_mm: 3.0, sink_mm: 2.8, ..oval.clone() }, "between 0.3 and 2.5 mm, not 2.8 mm");
        // It would vanish in the base.
        refused(Base { height_mm: 20.0, sink_mm: 9.0, ..oval }, "between 0.3 and 3 mm, not 9 mm");
        assert!(make(&Mesh::default(), &base(BaseShape::Oval, "")).is_err());
    }
}
