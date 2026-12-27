use miniaturist_geometry::glam::{Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    FigureError, Font, Part, base, lettering,
    repair::{Area, added},
    strengthen::Strengths,
    values,
};

/// Everything a person decides about a figure. The rest is computed from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Recipe {
    /// How the raw model is set upright.
    pub placement: Placement,
    /// Height of the figure without its base, in mm, before any repair. A flat cut makes it lower.
    pub height_mm: f32,
    /// How it will be printed.
    pub method: Method,
    /// Repairs, applied in this order.
    pub repairs: Vec<Repair>,
    /// What it stands on.
    pub base: Base,
}

/// How the raw model is set upright.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Placement {
    /// Turns the figure on its base, in degrees counter-clockwise seen from above. 0 has the head to the right.
    pub turn: f32,
    /// Direction in the file of the raw model that points up.
    pub up: Up,
    /// Sets the figure on its feet: tips it, and makes legs a little longer or shorter if they need it. Otherwise it keeps
    /// the tilt of the raw model.
    pub level: bool,
    /// Tips the figure further by hand, in degrees. Positive lowers the end that points right at turn 0.
    pub tip_lengthwise: f32,
    /// The same to the side. Positive lowers the side that faces the viewer at turn 0.
    pub tip_sideways: f32,
}

/// Direction in the file of a raw model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Up {
    /// As the model came.
    #[default]
    #[serde(rename = "z")]
    Z,
    /// The side seen from below.
    #[serde(rename = "-z")]
    MinusZ,
    /// The side seen at 180 degrees, as in files of many 3D programs.
    #[serde(rename = "y")]
    Y,
    /// The side seen at 0 degrees.
    #[serde(rename = "-y")]
    MinusY,
    /// The side seen at 90 degrees.
    #[serde(rename = "x")]
    X,
    /// The side seen at 270 degrees.
    #[serde(rename = "-x")]
    MinusX,
}

/// How the figure will be printed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Method {
    /// Home printer with a 0.4 mm nozzle.
    #[default]
    #[serde(rename = "filament-0.4")]
    Filament04,
    /// Home printer with a 0.2 mm nozzle.
    #[serde(rename = "filament-0.2")]
    Filament02,
    /// Powder print from a print service, in all colours that set_colours gives the figure.
    #[serde(rename = "print-service")]
    PrintService,
}

/// What a print method can do, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Thinnest part that comes out whole.
    pub wall: f32,
    /// Thinnest leg that carries the figure.
    pub leg: f32,
    /// Narrowest stroke of a letter.
    pub stroke: f32,
    /// How far letters stand out from the base.
    pub letter_height: f32,
    /// Material added around the feet, on each side.
    pub foot_boost: f32,
    /// Height above the base over which that material fades out. On small figures, it ends halfway up.
    pub foot_zone: f32,
}

/// A place on the figure, as parts of the figure's height: `z` 0 is the floor, 1 the top; `x` and `y` count from the
/// middle of the figure before it is turned on its base. So a spot keeps its meaning when size, base or turn change.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Spot {
    /// Towards the head of an unturned figure.
    pub x: f32,
    /// Away from the viewer.
    pub y: f32,
    /// Up.
    pub z: f32,
}

/// A repair of the solid body.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Repair {
    /// Takes off the thin part nearest to a place, such as a strap or a splinter, and what hangs on it alone. It is at
    /// most a twentieth of the figure's longest side thick.
    Remove {
        /// A place on the part.
        at: Spot,
    },
    /// Adds material around a place. It fades out towards the rim of the area. Where several of these repairs reach, only
    /// the one that adds most counts.
    Thicken {
        /// Middle of the area.
        at: Spot,
        /// Reach of the area, as part of the figure's height.
        radius: f32,
        /// Material added on each side in the middle, in mm.
        by_mm: f32,
        /// Adds it only where the figure is thinner than this, in mm, with a soft end. Then `by_mm` is the most that is
        /// added. None adds it to everything in the area.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        below_mm: Option<f32>,
    },
    /// Smooths an area. It fades out towards the rim. Several of these repairs add up.
    Smooth {
        /// Middle of the area.
        at: Spot,
        /// Reach of the area, as part of the figure's height.
        radius: f32,
        /// 0 changes nothing, 1 smooths strongly.
        strength: f32,
    },
    /// Closes a hole or a gap that is narrower than the area. A wide dent stays.
    CloseHole {
        /// Middle of the hole.
        at: Spot,
        /// Reach of the area, as part of the figure's height.
        radius: f32,
    },
    /// Cuts the underside flat, so that a ragged bottom sits cleanly on the base.
    CutFlat {
        /// Height of the cut above the lowest place, as part of the figure's height.
        height: f32,
        /// Direction that pointed up when it was cut, in the frame of the spots. None for `[0, 0, 1]`, as in cuts from before
        /// figures could be tipped. The figure stands on its last cut, so this decides how it is tipped.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        up: Option<[f32; 3]>,
    },
}

impl Repair {
    /// True if it only makes a part strong enough for the print, so that no photo should show it.
    pub(crate) fn is_for_print(&self) -> bool {
        matches!(self, Self::Thicken { .. })
    }

    /// The direction that points up on the plane of a flat cut.
    pub(crate) fn cut_direction(&self) -> Option<Vec3> {
        match self {
            Self::CutFlat { up, .. } => Some(up.map_or(Vec3::Z, Vec3::from).normalize_or(Vec3::Z)),
            _ => None,
        }
    }
}

/// What the figure stands on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Base {
    /// Outline of the base.
    pub shape: BaseShape,
    /// Thickness in mm.
    pub height_mm: f32,
    /// Distance between the feet and the rim in mm, for sizes that nobody has set. An oval comes closer to feet at the
    /// corners.
    pub margin_mm: f32,
    /// How deep the figure stands in the base, in mm. More hides a ragged underside.
    pub sink_mm: f32,
    /// Name in raised letters. Empty for none.
    pub name: String,
    /// Typeface of the name.
    pub font: Font,
    /// Size from left to right in mm, for a round base its diameter. None: as large as the figure needs.
    pub length_mm: Option<f32>,
    /// Size from front to back in mm. None: as large as the figure needs. A round base ignores it.
    pub width_mm: Option<f32>,
    /// How far it lies to the right and to the back of the place under the feet, in mm.
    pub move_mm: [f32; 2],
    /// Height of a capital letter in mm. None: as large as looks right and has room.
    pub letter_mm: Option<f32>,
    /// From where the name is read, in degrees: 0 from the front, 90 from the right, 180 from the back, -90 from the left.
    /// None: from the front, or from the right if that side is clearly longer.
    pub name_turn: Option<f32>,
    /// Middle of the name, to the right and to the back of the middle of the base, in mm. None: along the rim where it is
    /// read.
    pub name_at_mm: Option<[f32; 2]>,
    /// How far the letters stand out in mm. None: as far as suits the print method.
    pub relief_mm: Option<f32>,
}

/// Outline of the base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BaseShape {
    /// Follows the footprint.
    #[default]
    Oval,
    /// Circle.
    Round,
    /// Rectangle with rounded corners.
    Rectangle,
    /// The figure stands by itself.
    None,
}

impl Recipe {
    /// Refuses values that can't lead to a figure, and says which can.
    pub fn check(&self) -> Result<(), FigureError> {
        values::check(self)
    }

    /// The part of it that decides what a photo should show: nothing about turn and base, and nothing that was only
    /// thickened for the print. What was thickened before a part came off stays, because that decides what came off.
    pub fn in_photo(&self) -> Self {
        let mut in_photo = Self { base: Base::default(), ..self.clone() };
        in_photo.placement = self.placement.untouched();
        let last =
            self.repairs.iter().rposition(|repair| matches!(repair, Repair::Remove { .. })).unwrap_or(0);
        let kept = (0..).zip(&self.repairs).filter(|&(index, repair)| index < last || !repair.is_for_print());
        in_photo.repairs = kept.map(|(_, repair)| *repair).collect();
        in_photo
    }

    /// Lets the app set a part by itself again, as far as somebody has caused a problem with it: neither the depth of the
    /// figure in the base nor the thickness of that nor the relief of the letters changes.
    pub fn fit(&mut self, part: Part) {
        let Self { placement, base, .. } = self;
        match part {
            Part::Stand => {
                *placement = Placement { turn: placement.turn, up: placement.up, ..Placement::default() }
            }
            Part::Base => (base.length_mm, base.width_mm, base.move_mm) = (None, None, [0.0; 2]),
            Part::Name => (base.letter_mm, base.name_turn, base.name_at_mm) = (None, None, None),
        }
    }

    /// Sets everything about a part back to what the app chooses. Shape, turn, typeface and the name itself stay.
    pub fn make_automatic(&mut self, part: Part) {
        self.fit(part);
        let (base, usual) = (&mut self.base, Base::default());
        match part {
            Part::Stand => base.sink_mm = usual.sink_mm,
            Part::Base => (base.height_mm, base.margin_mm) = (usual.height_mm, usual.margin_mm),
            Part::Name => base.relief_mm = None,
        }
    }

    /// The parts that aren't as the app sets them by itself.
    pub fn by_hand(&self) -> Vec<Part> {
        let is_by_hand = |&part: &Part| {
            let mut automatic = self.clone();
            automatic.make_automatic(part);
            automatic != *self
        };
        [Part::Stand, Part::Base, Part::Name].into_iter().filter(is_by_hand).collect()
    }

    /// Makes values fit that something else has made impossible, such as another typeface or a thinner base: raises
    /// `letter_mm` to the smallest letters that can be printed and lowers `sink_mm` to what the base can take.
    pub fn follow(&mut self) -> Result<(), FigureError> {
        let smallest = lettering::smallest_mm(&self.base, &self.method.limits())?;
        if let (Some(letter), Some(smallest)) = (&mut self.base.letter_mm, smallest) {
            *letter = letter.max(smallest);
        }
        let [least, most] = base::sinks(&self.base, self.height_mm);
        if self.base.shape != BaseShape::None && self.base.sink_mm > most {
            self.base.sink_mm = ((most * 10.0).floor() / 10.0).max(least);
        }
        Ok(())
    }

    /// The height of capital letters in mm that makes the name on the base this long. It can lie outside of what can be
    /// printed.
    pub fn letters_for(&self, name_length_mm: f32) -> Result<f32, FigureError> {
        lettering::letters_for(&self.base, &self.method.limits(), name_length_mm)
    }

    /// Length in mm of the name on the base with capital letters of this height.
    pub fn name_length(&self, letter_mm: f32) -> Result<f32, FigureError> {
        lettering::name_length(&self.base, &self.method.limits(), letter_mm)
    }

    /// The smallest capital letters in mm that this method can print. None without a name.
    pub fn smallest_letters(&self) -> Result<Option<f32>, FigureError> {
        lettering::smallest_mm(&self.base, &self.method.limits())
    }

    /// How much material the repairs add at a spot, in mm, without those that only thicken what is too thin: how much they
    /// add there isn't known from the recipe alone, see [`crate::Figure::added_at`].
    pub(crate) fn added_at(&self, spot: Spot) -> f32 {
        let is_plain = |repair: &&Repair| !matches!(repair, Repair::Thicken { below_mm: Some(_), .. });
        let plain: Vec<Repair> = self.repairs.iter().filter(is_plain).copied().collect();
        added(&plain, 0.0, &Strengths::default())(spot.to_mm(1.0))
    }

    /// The most that repairs which only thicken what is too thin can add at a spot, in mm.
    pub(crate) fn most_added_to_thin(&self, spot: Spot) -> f32 {
        let most = |repair: &Repair| match *repair {
            Repair::Thicken { at, radius, by_mm, below_mm: Some(_) } => {
                by_mm * Area::new(at, radius).strength(spot.to_mm(1.0))
            }
            _ => 0.0,
        };
        self.repairs.iter().map(most).fold(0.0, f32::max)
    }
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            placement: Placement::default(),
            height_mm: 70.0,
            method: Method::default(),
            repairs: Vec::new(),
            base: Base::default(),
        }
    }
}

impl Default for Placement {
    fn default() -> Self {
        Self { turn: 0.0, up: Up::default(), level: true, tip_lengthwise: 0.0, tip_sideways: 0.0 }
    }
}

impl Placement {
    /// The part of it that decides the solid body: neither the turn nor the tips.
    pub(crate) fn untouched(&self) -> Self {
        Self { up: self.up, level: self.level, ..Self::default() }
    }

    /// Whether the figure stands as the app sets it by itself.
    pub fn is_automatic(&self) -> bool {
        self.level && self.tip_lengthwise == 0.0 && self.tip_sideways == 0.0
    }

    /// How it is tipped by hand.
    pub(crate) fn tip(&self) -> Quat {
        Quat::from_rotation_x(self.tip_sideways.to_radians())
            * Quat::from_rotation_y(self.tip_lengthwise.to_radians())
    }
}

impl Base {
    /// Whether its size and its place are those that the figure needs.
    pub(crate) fn is_automatic(&self) -> bool {
        self.length_mm.is_none() && self.width_mm.is_none() && self.move_mm == [0.0; 2]
    }

    /// Whether size, direction and place of the name are those that the app chooses.
    pub(crate) fn has_automatic_name(&self) -> bool {
        self.letter_mm.is_none() && self.name_turn.is_none() && self.name_at_mm.is_none()
    }
}

impl Up {
    pub(crate) const ALL: [Self; 6] = [Self::Z, Self::MinusZ, Self::Y, Self::MinusY, Self::X, Self::MinusX];

    /// The direction as an arrow.
    pub fn direction(self) -> Vec3 {
        match self {
            Self::Z => Vec3::Z,
            Self::MinusZ => Vec3::NEG_Z,
            Self::Y => Vec3::Y,
            Self::MinusY => Vec3::NEG_Y,
            Self::X => Vec3::X,
            Self::MinusX => Vec3::NEG_X,
        }
    }
}

impl Default for Base {
    fn default() -> Self {
        Self {
            shape: BaseShape::default(),
            height_mm: 4.0,
            margin_mm: 5.0,
            sink_mm: 1.0,
            name: String::new(),
            font: Font::default(),
            length_mm: None,
            width_mm: None,
            move_mm: [0.0; 2],
            letter_mm: None,
            name_turn: None,
            name_at_mm: None,
            relief_mm: None,
        }
    }
}

impl Method {
    /// What this method can do. These are rules of thumb that no test print has confirmed: for filament what usually works
    /// with such a nozzle, for a print service what several of them asked for on their web pages in December 2026.
    pub fn limits(self) -> Limits {
        match self {
            Self::Filament04 => Limits {
                wall: 1.2,
                leg: 2.5,
                stroke: 0.45,
                letter_height: 0.8,
                foot_boost: 0.3,
                foot_zone: 8.0,
            },
            Self::Filament02 => Limits { wall: 0.8, leg: 2.0, stroke: 0.25, ..Self::Filament04.limits() },
            Self::PrintService => Limits {
                wall: 2.0,
                leg: 3.0,
                stroke: 0.8,
                letter_height: 1.0,
                foot_boost: 0.6,
                foot_zone: 30.0,
            },
        }
    }
}

impl Spot {
    /// The place in mm for a figure of this height that stands on the floor.
    pub fn to_mm(self, height_mm: f32) -> Vec3 {
        Vec3::new(self.x, self.y, self.z) * height_mm
    }

    /// The other way round.
    pub fn from_mm(place: Vec3, height_mm: f32) -> Self {
        let p = place / height_mm;
        Self { x: p.x, y: p.y, z: p.z }
    }
}
