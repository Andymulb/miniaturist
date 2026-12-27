//! The name on the base: from a line of text to raised letters that can be printed.

mod outline;
mod solid;
mod text;

use miniaturist_geometry::{Mesh, glam::Vec2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Base, FigureError, Limits, base::Plate, values::within};
use outline::{Outline, grow, points};
use text::{EM, Line};

/// Typefaces for the name on the base. All are free for commercial use (SIL Open Font License).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Font {
    /// Handwriting.
    #[default]
    Script,
    /// Plain and even.
    Sans,
    /// Classic, with serifs.
    Serif,
    /// Soft and round.
    Round,
}

impl Font {
    const ALL: [Self; 4] = [Self::Script, Self::Sans, Self::Serif, Self::Round];

    /// The font file and the weight to use from it.
    fn file(self) -> (&'static [u8], f32) {
        match self {
            Self::Script => (include_bytes!("../../../assets/fonts/pacifico/Pacifico-Regular.ttf"), 400.0),
            Self::Sans => (include_bytes!("../../../assets/fonts/rubik/Rubik[wght].ttf"), 600.0),
            Self::Serif => (include_bytes!("../../../assets/fonts/bitter/Bitter[wght].ttf"), 700.0),
            Self::Round => (include_bytes!("../../../assets/fonts/quicksand/Quicksand[wght].ttf"), 700.0),
        }
    }
}

/// How deep the letters reach into the base, in mm.
const DEPTH: f32 = 0.2;
/// Distance between the name and the front rim, in mm.
const FRONT: f32 = 2.2;
/// Distance that every letter keeps from the rim, in mm. The rounding of the rim takes 0.7 of it.
const EDGE: f32 = 1.2;
/// Distance between the letters and the feet, in mm.
const FEET: f32 = 1.0;
/// What the letters leave free of the strip that is there for them, in mm.
const SPARE: f32 = 1.5;
/// A name takes at most this part of the plate's length. Chosen by eye, as the next one.
pub(crate) const LONGEST_NAME: f32 = 0.55;
/// Room that it leaves at both ends of the plate, in mm.
pub(crate) const ENDS: f32 = 6.0;
/// How far apart the places are that tell whether the figure stands on the name, in mm.
const PLACES: f32 = 0.3;

/// Refuses a name that can't be written on any base, and letters of a size that can't.
pub(crate) fn check(base: &Base, limits: &Limits) -> Result<(), FigureError> {
    let line = written(base)?;
    if let Some(letter) = base.letter_mm {
        let least = smallest_letter(&line, limits);
        within("letter_mm", "The height of the letters", letter, least, LARGEST_LETTERS, " mm")?;
    }
    Ok(())
}

/// The name in letters, or why it can't be written.
fn written(base: &Base) -> Result<Line, FigureError> {
    let (name, font) = (base.name.as_str(), base.font);
    let refuse = |why: &str| Err(FigureError::Recipe(why.into()));
    if name.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')) {
        return refuse("The name has to be plain text on one line. Take out line breaks and tabs.");
    }
    if name.chars().count() > 100 {
        return refuse("The name has more than 100 characters. Use a shorter one.");
    }
    let others = |c: char| c.is_alphanumeric() && !runs_to_the_left(c);
    if name.chars().any(runs_to_the_left) && name.chars().any(others) {
        return refuse(
            "The name mixes letters that run to the left with other letters or digits. Use only one kind.",
        );
    }
    let line = text::set(name, font)?;
    if line.outline.is_empty() {
        return refuse("The name is blank. Type a name or leave it empty.");
    }
    Ok(line)
}

/// Height in mm of the largest capital letters.
pub const LARGEST_LETTERS: f32 = 100.0;

/// The smallest capital letters in mm that can be printed. `None` without a name.
pub(crate) fn smallest_mm(base: &Base, limits: &Limits) -> Result<Option<f32>, FigureError> {
    if base.name.is_empty() {
        return Ok(None);
    }
    Ok(Some(smallest_letter(&written(base)?, limits)))
}

/// The capital letters in mm that make a name this long. They can lie outside of what can be printed.
pub(crate) fn letters_for(base: &Base, limits: &Limits, length: f32) -> Result<f32, FigureError> {
    let line = written(base)?;
    let [min, max] = line.box_around;
    let scale = length / (max.x - min.x);
    let scale = match bolder(&line, scale, limits) {
        0.0 => scale,
        // Where strokes are made wider, a part of the length is always the same.
        _ => (length - limits.stroke) / (max.x - min.x - line.stroke),
    };
    Ok(scale * line.cap_height)
}

/// Length in mm of a name with capital letters of this height.
pub(crate) fn name_length(base: &Base, limits: &Limits, letter: f32) -> Result<f32, FigureError> {
    let line = written(base)?;
    Ok(size(&line, letter / line.cap_height, limits).x)
}

/// In steps of a tenth of a millimetre, so that the number that people see is one that works.
fn smallest_letter(line: &Line, limits: &Limits) -> f32 {
    (smallest(line, limits) * line.cap_height * 10.0).ceil() / 10.0
}

/// A name in letters of a size, before it has a place on a base.
pub(crate) struct Lettering {
    line: Line,
    limits: Limits,
    /// Size of the type in mm per em, if somebody has set it.
    by_hand: Option<f32>,
}

/// A name at its place on a plate, seen from the side where it is read.
pub(crate) struct Letters {
    /// What is left of it on the flat top.
    outline: Outline,
    place: Place,
    heights: [f32; 2],
    /// Height of a capital letter in mm.
    pub letter: f32,
    pub smallest: f32,
    /// The corners of a box around it: lower left, lower right, upper right, upper left.
    pub corners: [Vec2; 4],
    /// How far it reaches beyond the flat top, in mm, and where it does that most.
    pub over: f32,
    pub over_edge: Vec2,
    /// Places all over it.
    pub places: Vec<Vec2>,
}

/// Where an outline lies on a plate.
struct Place {
    /// Where its origin is, in mm.
    start: Vec2,
    /// Direction in which it is read.
    ahead: Vec2,
    /// Steps of its grid per mm.
    steps: f32,
}

impl Place {
    fn on_plate(&self, point: Vec2) -> Vec2 {
        self.start + self.ahead.rotate(point / self.steps)
    }

    fn on_outline(&self, place: Vec2) -> Vec2 {
        Vec2::new(self.ahead.x, -self.ahead.y).rotate(place - self.start) * self.steps
    }
}

impl Lettering {
    /// `None` for a base without a name.
    pub fn new(base: &Base, limits: &Limits) -> Result<Option<Self>, FigureError> {
        if base.name.is_empty() {
            return Ok(None);
        }
        let line = text::set(&base.name, base.font)?;
        let by_hand = base.letter_mm.map(|letter| letter / line.cap_height);
        Ok(Some(Self { line, limits: *limits, by_hand }))
    }

    /// Length of a plate that looks right with letters of a size that somebody has set, and depth of the strip in front
    /// that they need.
    pub fn needs(&self) -> Option<Vec2> {
        let size = size(&self.line, self.by_hand?, &self.limits);
        let length = (size.x / LONGEST_NAME).max(size.x + 2.0 * ENDS);
        Some(Vec2::new(length, size.y + SPARE + FEET))
    }

    /// The same name in the smallest letters that can be printed, if nobody has set a size and none has room on a plate. Then
    /// the plate can grow for them.
    pub fn smaller(&self, plate: &Plate) -> Option<Self> {
        let Self { line, limits, by_hand } = self;
        let least = smallest_letter(line, limits) / line.cap_height;
        let is_needed = by_hand.is_none() && self.fitting(plate).is_none();
        is_needed.then(|| Self { line: line.clone(), limits: *limits, by_hand: Some(least) })
    }

    /// How far letters of a size that somebody has set reach under the feet.
    pub fn lacks(&self, plate: &Plate) -> f32 {
        self.by_hand.map_or(0.0, |scale| {
            let (start, _) = self.in_front(plate, scale);
            self.under_feet(plate, scale, start)
        })
    }

    /// How far a line reaches under the feet, or too close to them.
    fn under_feet(&self, plate: &Plate, scale: f32, start: Vec2) -> f32 {
        let [_, max] = self.line.box_around;
        start.y + max.y * scale + bolder(&self.line, scale, &self.limits) + FEET - plate.feet
    }

    /// The largest type that has room between the rim and the feet, in mm per em, and where the line starts. None if the
    /// letters would be too small.
    fn fitting(&self, plate: &Plate) -> Option<(f32, Vec2)> {
        let Self { line, limits, .. } = self;
        let [min, max] = line.box_around;
        let place = |scale: f32| {
            let (start, is_inside) = self.in_front(plate, scale);
            (is_inside && self.under_feet(plate, scale, start) <= 0.0).then_some((scale, start))
        };
        let usual = (plate.name_length() / (max.x - min.x)).min((plate.strip - SPARE) / (max.y - min.y));
        let smallest = smallest(line, limits);
        let largest = usual.max(smallest);
        (0..=100).find_map(|i| place(largest + (smallest - largest) * i as f32 / 100.0))
    }

    /// Where the line starts so that it is as close to the rim as looks right, whatever is behind it, and whether it stays
    /// between the ends of the plate.
    fn in_front(&self, plate: &Plate, scale: f32) -> (Vec2, bool) {
        let [min, max] = self.line.box_around;
        let bold = bolder(&self.line, scale, &self.limits);
        let x = -(min.x + max.x) / 2.0 * scale;
        // Wide names move towards the feet until their ends have left the rim too. Beyond the ends of the plate, that
        // doesn't help.
        let near = plate.front(0.0, FRONT) - min.y * scale;
        let fronts = points(&self.line.outline).map(|p| p / EM);
        let fronts = fronts.map(|p| plate.front(p.x * scale + x, EDGE + bold) - p.y * scale);
        let (y, is_inside) = fronts.fold((near, true), |(y, is_inside), front| match front.is_finite() {
            true => (y.max(front), is_inside),
            false => (y, false),
        });
        (Vec2::new(x, y), is_inside)
    }

    /// Puts the letters on a plate. `turn` is how far they are turned against its front, in degrees, `middle` their middle
    /// if somebody has set it.
    ///
    /// Letters whose size nobody has set are as large as fits. If none do, they are the smallest that can be printed, and
    /// lie over the rim or under the feet.
    pub fn on(&self, plate: &Plate, turn: f32, middle: Option<Vec2>, relief: Option<f32>) -> Letters {
        /// The letters end a little inside of the flat top, so that both surfaces never meet in a line.
        const INSIDE: f32 = 0.05;
        let Self { line, limits, by_hand } = self;
        let least = smallest_letter(line, limits) / line.cap_height;
        let fitting = if by_hand.is_none() { self.fitting(plate) } else { None };
        let (scale, start) = fitting.unwrap_or_else(|| {
            let scale = by_hand.unwrap_or(least);
            (scale, self.in_front(plate, scale).0)
        });
        let steps = EM / scale;
        let bold = bolder(line, scale, limits);
        let whole = grow(&line.outline, (bold * steps).ceil() as i32);
        let [min, max] = line.box_around.map(|corner| corner * scale);
        let center = (min + max) / 2.0;
        let ahead = Vec2::from_angle(turn.to_radians());
        let start = match middle {
            None if turn == 0.0 => start,
            middle => middle.unwrap_or(start + center) - ahead.rotate(center),
        };
        let place = Place { start, ahead, steps };
        let ends = points(&whole).map(|p| place.on_plate(p));
        let ends = ends.map(|p| (plate.beyond(p, Plate::ROUNDING), p));
        let (over, over_edge) = ends.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default();
        let outline = if over > 0.0 {
            let rim = plate.rim(Plate::ROUNDING + INSIDE);
            let flat: Vec<Vec2> = rim.into_iter().map(|p| place.on_outline(p)).collect();
            outline::common(&whole, &outline::area(&flat))
        } else {
            whole.clone()
        };
        let corner = |x: f32, y: f32| place.on_plate(Vec2::new(x, y) * steps);
        let (min, max) = (min - bold, max + bold);
        // Large letters need fewer places for their size.
        let apart = PLACES.max((max - min).max_element() / 200.0);
        let places = outline::places_on(&whole, apart * steps).into_iter().chain(points(&whole));
        Letters {
            outline,
            heights: [plate.top - DEPTH, plate.top + relief.unwrap_or(limits.letter_height)],
            letter: scale * line.cap_height,
            smallest: smallest_letter(line, limits),
            corners: [corner(min.x, min.y), corner(max.x, min.y), corner(max.x, max.y), corner(min.x, max.y)],
            over,
            over_edge,
            places: places.map(|p| place.on_plate(p)).collect(),
            place,
        }
    }
}

impl Letters {
    /// The letters as closed bodies. `None` if nothing of them is on the flat top.
    pub fn build(&self) -> Option<Mesh> {
        let place = |p: Vec2| self.place.on_plate(p);
        (!self.outline.is_empty()).then(|| solid::raise(&self.outline, self.heights, place))
    }
}

/// Is this a letter of Hebrew, Arabic or one of their relatives? A line can only be set in one direction, and digits
/// always run to the right.
fn runs_to_the_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}') && !c.is_numeric()
}

/// Length and height of a name in mm.
fn size(line: &Line, scale: f32, limits: &Limits) -> Vec2 {
    let [min, max] = line.box_around;
    (max - min) * scale + 2.0 * bolder(line, scale, limits)
}

/// The smallest type that can be printed and read, in mm per em.
fn smallest(line: &Line, limits: &Limits) -> f32 {
    // A small e is three strokes and two gaps high, and the gaps have to print as well.
    let height = 5.0 / line.x_height;
    // Narrow counters, such as those of a handwritten p, stay open by half a stroke, even if the strokes had to be
    // made wider.
    let counter = 1.5 / (line.stroke + line.counter);
    limits.stroke * height.max(counter)
}

/// Material that the letters need on every side so that their narrowest stroke can be printed, in mm.
fn bolder(line: &Line, scale: f32, limits: &Limits) -> f32 {
    ((limits.stroke - line.stroke * scale) / 2.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BaseShape, Method,
        base::tests::{FEET_AT, animal, pedestal, to_edge},
    };

    const METHODS: [Method; 3] = [Method::Filament04, Method::Filament02, Method::PrintService];

    /// Letters on the base of a figure 65 mm long and 70 mm high, times `size`. Checks that they are closed and stand
    /// on the flat top, in front of the paws.
    fn make(base: &Base, method: Method, size: f32) -> Result<Mesh, FigureError> {
        let limits = method.limits();
        let made = pedestal(&animal(65.0 * size, 22.0 * size, 70.0 * size), base, &limits)?;
        let letters = made.letters.unwrap();
        assert!(letters.surface().is_closed(), "{:?}", letters.surface());
        assert!(letters.volume() > 0.0);
        let bounds = letters.bounds().unwrap();
        assert!((bounds.min.z - (made.layout.top - 0.2)).abs() < 1e-4);
        assert!((bounds.max.z - (made.layout.top + limits.letter_height)).abs() < 1e-4);
        assert!((bounds.center().x - FEET_AT.x).abs() < 1e-3, "not in the middle: {bounds:?}");
        let paws = FEET_AT.y - 0.4 * 22.0 * size;
        assert!(bounds.max.y < paws - 0.99, "{bounds:?} is too close to the paws at {paws}");
        let rim = to_edge(&made.base.unwrap(), &letters.positions);
        assert!(rim > 0.3, "{rim} mm between the letters and the edge");
        Ok(letters)
    }

    fn named(name: &str, font: Font) -> Base {
        Base { name: name.into(), font, ..Base::default() }
    }

    #[test]
    fn names_become_closed_letters_on_the_base() {
        for name in ["Zoë", "Müller", "Żaneta", "Ágnes", "Mr. Fluffy 2", "I", " Max "] {
            for font in Font::ALL {
                for method in METHODS {
                    make(&named(name, font), method, 1.0).unwrap_or_else(|e| panic!("{name} {font:?}: {e}"));
                }
            }
        }
    }

    #[test]
    fn strokes_keep_their_width_up_to_the_top() {
        let letters = make(&named("Maximilian", Font::Round), Method::PrintService, 1.0).unwrap();
        let bounds = letters.bounds().unwrap();
        let [floor, lid] = [bounds.min.z, bounds.max.z].map(|z| {
            let level = |t: &[u32; 3]| letters.corners(*t).iter().all(|p| p.z == z);
            letters.with_triangles(letters.triangles.iter().copied().filter(level).collect()).area()
        });
        assert!((lid - floor).abs() < 1e-3, "{lid} mm² above {floor} mm²");
    }

    #[test]
    fn size_and_place_follow_the_base() {
        let measure = |name| {
            let limits = Method::Filament04.limits();
            let made = pedestal(&animal(65.0, 22.0, 70.0), &named(name, Font::Sans), &limits).unwrap();
            [made.base, made.letters].map(|mesh| mesh.unwrap().bounds().unwrap())
        };
        // A short name is as high as the strip for it allows: 0.13 x 70 + 0.5 mm.
        let [base, letters] = measure("Zoë");
        assert!((letters.size().y - 9.6).abs() < 0.01, "{letters:?}");
        assert!((letters.min.y - base.min.y - 2.2).abs() < 0.01, "{letters:?} on {base:?}");
        // A long one takes 55 % of the length.
        let [base, letters] = measure("Maximilian");
        assert!((letters.size().x - 0.55 * base.size().x).abs() < 0.01, "{letters:?} on {base:?}");
    }

    #[test]
    fn every_shape_has_room_for_the_name() {
        for shape in [BaseShape::Oval, BaseShape::Round, BaseShape::Rectangle] {
            make(&Base { shape, ..named("Maximilian", Font::Script) }, Method::Filament04, 1.0).unwrap();
        }
    }

    #[test]
    fn names_stay_on_the_flat_top_and_away_from_the_paws() {
        for shape in [BaseShape::Oval, BaseShape::Round, BaseShape::Rectangle] {
            // There is hardly any room between rim and paws. `make` checks the distances.
            make(&Base { shape, margin_mm: 1.2, ..named("Peggy", Font::Script) }, Method::Filament04, 1.0)
                .unwrap();
            // Among these are names that just fit between the ends, and those for which the base has to grow.
            let length = |letters: usize| {
                let base = Base { shape, ..named(&"n".repeat(letters), Font::Sans) };
                make(&base, Method::Filament04, 1.0).unwrap();
                let made = pedestal(&animal(65.0, 22.0, 70.0), &base, &Method::Filament04.limits()).unwrap();
                made.layout.base.unwrap().length
            };
            let lengths: Vec<f32> = (15..35).map(length).collect();
            assert!(lengths[0] < 85.0 && lengths[19] > 100.0, "{shape:?}: {lengths:?}");
        }
    }

    #[test]
    fn handwriting_joins_its_letters() {
        let bodies = |font| make(&named("mama", font), Method::Filament04, 1.0).unwrap().bodies().len();
        assert_eq!((bodies(Font::Script), bodies(Font::Sans)), (1, 4));
    }

    #[test]
    fn a_base_grows_for_a_long_name() {
        let name = "Bartholomew Montgomery Fitzgerald Junior";
        assert_eq!(name.len(), 40);
        for font in Font::ALL {
            for size in [1.0, 2.0] {
                make(&named(name, font), Method::Filament04, size).unwrap();
            }
        }
        // Nothing longer can be printed.
        let error =
            make(&named(&"W".repeat(100), Font::Script), Method::Filament04, 1.0).unwrap_err().to_string();
        assert!(error.contains("no room for this name"), "{error}");
    }

    #[test]
    fn high_letters_have_room_in_front_of_the_paws() {
        for size in [0.4, 0.5, 0.6, 0.7, 0.8] {
            make(&named("Peggy", Font::Script), Method::PrintService, size).unwrap();
        }
    }

    #[test]
    fn smallest_letters_can_be_printed_and_read() {
        for font in Font::ALL {
            for name in ["aeo", "Bdpg8&", "Åøţģé"] {
                let line = text::set(name, font).unwrap();
                for limits in METHODS.map(Method::limits) {
                    let scale = smallest(&line, &limits);
                    let steps = EM / scale;
                    let by = (bolder(&line, scale, &limits) * steps).ceil() as i32;
                    let [stroke, gap] = [0.98, 0.48].map(|part| (part * limits.stroke * steps) as i32);
                    // Each part alone, because an accent that touches its letter isn't a narrow stroke.
                    for part in &line.outline {
                        let part = grow(&vec![part.clone()], by);
                        assert_eq!(outline::narrowest_stroke(&part, stroke), stroke, "{name} {font:?}");
                        assert_eq!(outline::narrowest_counter(&part, gap), gap, "{name} {font:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn length_and_letter_height_lead_to_each_other() {
        for font in Font::ALL {
            for limits in METHODS.map(Method::limits) {
                let base = named("Bella", font);
                for length in [15.0, 40.0, 200.0] {
                    let letter = letters_for(&base, &limits, length).unwrap();
                    let back = name_length(&base, &limits, letter).unwrap();
                    assert!((back - length).abs() < 0.01, "{font:?}: {back} instead of {length}");
                }
            }
        }
    }

    #[test]
    fn letters_can_be_as_small_as_can_be_printed_but_not_smaller() {
        for font in Font::ALL {
            for method in METHODS {
                let limits = method.limits();
                let least = smallest_mm(&named("Bella", font), &limits).unwrap().unwrap();
                let with = |letter| Base { letter_mm: Some(letter), ..named("Bella", font) };
                check(&with(least), &limits).unwrap();
                make(&with(least), method, 1.0).unwrap();
                let error = check(&with(least - 0.05), &limits).unwrap_err().to_string();
                assert!(error.contains(&format!("between {least} and 100 mm")), "{error}");
            }
        }
        assert_eq!(smallest_mm(&Base::default(), &Method::Filament04.limits()).unwrap(), None);
    }

    #[test]
    fn same_name_same_letters() {
        let [a, b] =
            [(); 2].map(|()| make(&named("Zoë & Mia", Font::Script), Method::Filament04, 1.0).unwrap());
        assert_eq!(a, b);
    }

    #[test]
    fn impossible_names_are_refused() {
        for (name, hint) in [
            ("Max\nMoritz", "one line"),
            ("Max\u{2028}Moritz", "one line"),
            ("  ", "blank"),
            ("\u{a0}\u{200b}", "blank"),
            ("Bella 🐶", "lacks \"🐶\", and no other"),
            ("Ĳsbrand", "lacks \"Ĳ\", but sans has"),
            ("Rex רקס", "run to the left"),
            ("רקס 12", "run to the left"),
            ("فلفل ١٢", "run to the left"),
            (&"x".repeat(101), "100 characters"),
        ] {
            let error =
                check(&named(name, Font::Script), &Method::Filament04.limits()).expect_err(hint).to_string();
            assert!(error.contains(hint), "{error}");
        }
    }
}
