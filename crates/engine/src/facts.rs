//! The facts of an answer for programs: what its sentences say, as numbers and codes. `words.rs` makes the sentences.
//!
//! A test writes the same types for the browser into `web/src/engine.ts`.

use std::{iter, path::PathBuf};

use jiff::Timestamp;
use miniaturist_colours::{Called, Colour, ColourName, Colours, Cost, Place, Spread, called};
use miniaturist_compare::{Difference, Kind, PhotoResult, Verdict};
use miniaturist_figure::{
    Base, Cure, FindingKind, FootState, Method, Note, Part, Piece, Placement, Recipe, Repair, Severity, Spot,
    Stand, Standing, Up,
};
use miniaturist_geometry::{
    glam::{Vec2, Vec3},
    picture::Camera,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    drafts::DraftFact,
    finished::{Known, Photos},
    history::{self, HistoryEntry},
    next::{Next, next},
    photo_colours::Shown,
    project::{CutOut, Export, Project},
    words::no_subject_in,
};

/// How many changes a project tells before and after the present state, and how many exports.
pub(crate) const NEAR: usize = 15;

/// A place in mm on the finished figure: x to the viewer's right, y away from the viewer, z up from the floor.
pub(crate) type At = [f32; 3];

/// What is known about the figure of a project.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Answers {
    /// Id of the project.
    pub project: String,
    /// Stands for this figure and no other. None if the figure as it is now hasn't been made yet.
    pub figure: Option<String>,
    /// Can it be printed? None without a figure.
    pub print_check: Option<PrintCheck>,
    /// Does it match the photo?
    pub photo_answer: PhotoAnswer,
    /// What the comparison with the photos has found. None if nobody has compared them yet or if there is nothing to
    /// compare.
    pub photo_match: Option<PhotoMatch>,
    /// How the figure stands, and its base and name in numbers. None without a figure.
    pub standing: Option<StandingFact>,
    /// The colours of the print. None without a figure.
    pub colours: Option<ColoursFact>,
    /// What the figure shows other than the raw model. None without a figure.
    pub on_purpose: Option<OnPurpose>,
    /// What happened on the way that a person should know.
    pub notes: Vec<NoteFact>,
    /// The first of them makes sense next. Each of the others comes next if a person leaves everything before it as it is.
    pub next: Vec<Next>,
    /// Only in the answer to "repair".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repaired: Option<Repaired>,
}

/// Answer to "Can it be printed?".
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PrintCheck {
    /// Nothing was found that spoils the print. Warnings may remain.
    pub passed: bool,
    pub method: Method,
    /// Length, depth and height.
    pub size_with_base_mm: [f32; 3],
    /// Height of the base's upper side; 0 without a base.
    pub base_top_mm: f32,
    pub volume_mm3: f64,
    pub thinnest_leg: Option<ThinnestLeg>,
    /// How far every thickness can be off.
    pub accuracy_mm: f32,
    /// All problems, the worst first.
    pub problems: Vec<Problem>,
    /// How many of them are only warnings.
    pub warnings: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ThinnestLeg {
    pub diameter_mm: f32,
    pub at: At,
}

/// Something that the print check has found. Its lengths are in mm, volumes in mm³.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Problem {
    /// Names the problem for "repair". Only for this figure: the next one has other ids.
    pub id: String,
    #[serde(flatten)]
    pub kind: FindingKind,
    pub severity: Severity,
    pub at: At,
    /// What "fix" would carry out: a repair that has been tried out, or letting the app set a part by itself again.
    pub repair: Option<CureFact>,
}

/// How the figure stands. All lengths and places on the finished figure.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct StandingFact {
    /// Legs and what looks like them, such as a tail that hangs low, the lowest first.
    pub feet: Vec<FootFact>,
    /// It stands on something wide, such as the underside of a sitting figure, and not only on feet.
    pub is_flat: bool,
    /// How far the app has tipped the raw model so that it stands, in degrees. What was tipped by hand isn't in it.
    pub tipped_degrees: f32,
    /// None without a base.
    pub base: Option<BaseFact>,
    /// None without a name.
    pub name: Option<NameFact>,
    /// What isn't as the app sets it by itself. `set_base(automatic)` takes these parts.
    pub by_hand: Vec<Part>,
}

/// The lower end of a leg, or of something that looks like one.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct FootFact {
    /// Its lowest place.
    pub at: At,
    /// How far it ends above the base, or above the ground without one. 0 if it stands.
    pub gap_mm: f32,
    pub state: FootState,
    /// How far it reaches beyond the flat top of the base.
    pub over_mm: f32,
    /// How much longer the app has made its leg so that it stands, or shorter if it is negative.
    pub leg_mm: f32,
}

/// The base as it is, whether somebody has set its size or the app.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct BaseFact {
    /// From left to right.
    pub length_mm: f32,
    /// From front to back.
    pub width_mm: f32,
    pub thickness_mm: f32,
    /// Its middle, seen from above.
    pub middle: [f32; 2],
    /// Its outline, seen from above, counter-clockwise.
    pub rim: Vec<[f32; 2]>,
}

/// The name as it is, whether somebody has set its size and place or the app.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct NameFact {
    /// Height of a capital letter.
    pub letter_mm: f32,
    /// The smallest letters that can be printed.
    pub smallest_letter_mm: f32,
    /// Length of the whole name.
    pub length_mm: f32,
    /// How far it stands out.
    pub relief_mm: f32,
    /// From where it is read, in degrees: 0 from the front, 90 from the right, 180 from the back, -90 from the left.
    pub turn: f32,
    /// Its middle, to the right and to the back of the middle of the base.
    pub at_mm: [f32; 2],
    /// The corners of a box around it, seen from above. For whoever reads it: lower left, lower right, upper right, upper
    /// left.
    pub corners: [[f32; 2]; 4],
    /// How far it reaches beyond the flat top of the base. That part is cut off.
    pub over_mm: f32,
    /// The figure stands on a part of it.
    pub is_covered: bool,
}

/// A repair with the names and units that the operation "repair" uses. The place is None as long as the figure hasn't
/// been made, because only then it's known where the figure stands on its base.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub(crate) enum RepairFact {
    Remove {
        at: Option<At>,
    },
    /// `amount_mm` is how much thicker than the raw model it gets there on each side, not how much thicker than before.
    Thicken {
        at: Option<At>,
        radius_mm: f32,
        amount_mm: f32,
        /// Only where the figure is thinner than this. Then amount_mm is the most that is added.
        #[serde(skip_serializing_if = "Option::is_none")]
        below_mm: Option<f32>,
    },
    Smooth {
        at: Option<At>,
        radius_mm: f32,
        strength: f32,
    },
    CloseHole {
        at: Option<At>,
        radius_mm: f32,
    },
    CutFlat {
        amount_mm: f32,
    },
}

/// What helps against a problem.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum CureFact {
    Repair(RepairFact),
    Part(PartFact),
}

/// No repair, but what cures a problem that somebody has caused by hand. It takes back only what causes it: for "stand" how
/// the figure is tipped, for "base" its size and place, for "name" its size, direction and place.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub(crate) enum PartFact {
    Fit { part: Part },
}

/// Answer to "Does it match the photo?" in short.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub(crate) enum PhotoAnswer {
    /// There is no photo.
    NoPhoto,
    /// No subject was found in the photo, and nobody has given a cut-out.
    NoSubject,
    /// Nobody has compared them yet.
    NotCompared,
    /// The comparison didn't work.
    Failed,
    /// It isn't clear from where the photo was taken, so it says nothing.
    Unclear,
    /// Another side of the raw model is up in the photo.
    OtherSideUp,
    /// The outline differs for sure. This is the largest difference.
    Differs {
        #[serde(flatten)]
        largest: Gap,
    },
    /// The outline matches to within so many mm.
    Matches {
        within_mm: f32,
        /// The largest place where it may differ all the same. That is a guess, because the cut-out is unsure there.
        may_differ: Option<Gap>,
        /// So many other photos say nothing, because it isn't clear from where they were taken.
        unclear: usize,
    },
}

/// What the comparison with the photos has found, or in a sentence why it didn't work.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum PhotoMatch {
    Failed {
        failed: String,
        /// Id of the photo whose cut-out has to be corrected.
        photo: String,
    },
    Compared {
        /// Photos from clearly different sides agree with the figure, so that its thickness is checked too.
        depth_checked: bool,
        photos: Vec<PhotoFact>,
        /// How to turn the figure so that the side in the photo faces the viewer. None if it nearly does.
        turn_to_front: Option<TurnToFront>,
    },
}

/// What one photo says about the figure.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PhotoFact {
    /// Id of the photo.
    pub photo: String,
    pub verdict: Verdict,
    /// Differences up to this size can't be told from the error of the measurement.
    pub measurement_error_mm: f32,
    /// Those that are sure come first, and the largest of them first.
    pub differences: Vec<DifferenceFact>,
    /// From where the photo was taken. None if that isn't clear.
    pub camera: Option<CameraFact>,
    /// The side of the raw model that is up in the photo. None if that isn't clear.
    pub up: Option<Up>,
    /// The outline only fits a photo taken from straight above or below.
    pub is_steep: bool,
}

/// A place where the figure differs from the photo.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct DifferenceFact {
    #[serde(flatten)]
    pub size: Gap,
    pub at: At,
    /// Pixels of the photo from its upper left corner.
    pub in_photo_px: [f32; 2],
    /// False for a guess: the cut-out may be wrong there.
    pub is_sure: bool,
}

/// How much the figure lacks, or has more than the photo shows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Gap {
    pub kind: Kind,
    pub size_mm: f32,
}

/// A camera without lens faults that looks at the finished figure. In its own frame it looks along -z, with x to the right
/// and y up.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct CameraFact {
    /// Turns places on the finished figure into places in the camera's frame: the three columns of the matrix, then the
    /// shift.
    pub from_world: [f32; 12],
    /// Distance of the picture plane, in pixels of the photo.
    pub focal_px: f32,
    /// Where the line of sight meets the photo, in pixels from its upper left corner.
    pub center_px: [f32; 2],
}

/// How to turn the figure so that the side in a photo faces the viewer, or the long side nearer to it if the figure is clearly
/// longer than wide.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct TurnToFront {
    /// Id of the photo.
    pub photo: String,
    /// From where it was taken, in degrees around the figure.
    pub from: f32,
    /// The value for `change_settings(turn)`. Always a whole quarter: in between, the figure would stand askew on its base.
    pub turn: f32,
}

/// The filaments that the print needs, and what each of them is for. Or all colours of the figure.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ColoursFact {
    /// Stands for these colours of this figure and for no others.
    pub id: String,
    /// The browser gets them for the points of the fine surface, and not for those of the plain one.
    pub is_fine: bool,
    /// The figure has all colours of `chosen_colours.figure`. Only for a print service.
    pub full: Option<FullFact>,
    /// Where else than from one filament the figure can get its colours. None if there is nothing.
    pub all_from: Option<AllFrom>,
    /// Those of `all_from` aren't there yet. To make them takes minutes.
    pub to_make: bool,
    /// What the photo tells about them. None if the figure doesn't have them, or if nobody has measured it yet.
    pub from_photo: Option<FromPhoto>,
    /// In the order of their numbers: the first one is filament 1. None of them in full colour, or if the app hasn't chosen
    /// them yet.
    pub filaments: Vec<FilamentFact>,
    /// The numbers of the filaments for the figure. A single one, unless it has the colours of the photo or its 3D model. None
    /// in full colour.
    pub figure: Vec<usize>,
    /// The app has chosen those for the figure.
    pub is_suggestion: bool,
    /// What a person has chosen for the figure, but no area of it gets.
    pub unused: Vec<NamedColour>,
    /// None in full colour or without a base. The nearest one if the print has no room for the colour that was chosen.
    pub base: Option<usize>,
    /// None in full colour or without a name.
    pub name: Option<usize>,
    /// Places on the figure that somebody has coloured by hand. Full colour leaves whole areas out.
    pub places: Vec<PlaceFact>,
    /// What the changes of the filament cost. None if there are none, or if nobody has counted them yet.
    pub cost: Option<Cost>,
}

/// A place on the figure with a colour that somebody has chosen.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct PlaceFact {
    /// Where it is on the finished figure. None as long as that isn't made.
    pub at: Option<At>,
    /// How large the dot is across. None means the whole marking that lies there.
    pub size_mm: Option<f32>,
    pub colour: NamedColour,
    /// The number of the filament that prints it. That is the nearest one if the print has no room for its colour. None in
    /// full colour, in the history, or as long as nobody has counted.
    pub filament: Option<usize>,
}

impl PlaceFact {
    pub fn of(place: &Place, height_mm: f32, stand: Option<&Stand>) -> Self {
        Self {
            at: stand.map(|stand| stand.place(place.at).into()),
            size_mm: place.size.map(|size| size * height_mm),
            colour: NamedColour::of(place.colour),
            filament: None,
        }
    }
}

/// The single colours beside a figure in full colour.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct FullFact {
    /// None without a base.
    pub base: Option<NamedColour>,
    /// None without a name.
    pub name: Option<NamedColour>,
}

/// Where a figure can get all its colours from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AllFrom {
    /// The raw model has colours.
    Model,
    /// The app has made the raw model from a photo, and can make colours for it.
    Photo,
}

/// What a photo tells about colours that come from it.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct FromPhoto {
    /// Id of the photo.
    pub photo: String,
    /// How much of the figure it shows, from 0 to 1. All other colours are a guess. None if the comparison didn't find the side
    /// that the photo shows, so that all of them are one.
    pub shows: Option<f32>,
    /// From where it does, as a direction of length 1 on the finished figure. None together with `shows`.
    pub from: Option<[f32; 3]>,
    /// The app has compared the colours of the raw model with the side that the photo shows, and matched all of them to it.
    /// False if it didn't find that side: then they are those of the AI model.
    pub is_matched: bool,
}

/// One filament of a print.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct FilamentFact {
    /// None if any colour will do.
    pub colour: Option<NamedColour>,
    /// How the app shows it: its colour, or a plain one if any will do.
    pub shown: Colour,
    /// How much of the figure it gets, from 0 to 1. Base and name don't count. None if nobody has counted it yet.
    pub share: Option<f32>,
}

/// A colour with what it is called.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct NamedColour {
    pub colour: Colour,
    #[serde(flatten)]
    pub called: Called,
}

/// What the figure shows other than the raw model: how many repairs of each kind have worked, and how thick they went on.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct OnPurpose {
    pub thickened: usize,
    /// The most that one of these added, on each side.
    pub thickened_up_to_mm: f32,
    pub taken_off: usize,
    pub smoothed: usize,
    pub holes_closed: usize,
    pub cut_flat: usize,
    /// Feet get a little thicker above the base, up to so much on each side. 0 without a base.
    pub feet_up_to_mm: f32,
    /// Legs were made up to so much longer or shorter, so that all feet stand. 0 if none was.
    pub legs_up_to_mm: f32,
}

/// Something that happened while making the figure.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "note", rename_all = "snake_case")]
pub(crate) enum NoteFact {
    /// Loose parts of the raw model were left out. `at` and `length_mm` are those of the longest one, `in_model` is its
    /// place on the raw model, in the unit of that.
    LooseParts { count: usize, at: At, in_model: [f32; 3], length_mm: f32 },
    /// The figure was tipped onto its feet.
    Levelled { degrees: f32 },
    /// It would have to be tipped so far that it was left as it is. The wrong side may be up.
    NotLevelled { degrees: f32 },
    /// This share of the surface, from 0 to 1, was missing in the raw model and is made up. `at` is in the largest part.
    MadeUp { share: f32, at: At },
    /// Hidden spaces were filled.
    FilledCavities { volume_mm3: f64 },
    /// The strands of a shaggy coat were joined to thicker locks with so much material.
    JoinedStrands { volume_mm3: f64 },
    /// Legs were made longer or shorter so that all feet stand. Each number is the most of all legs, 0 if none was.
    LegsFitted { longer_mm: f32, shorter_mm: f32 },
    /// A part ends in the air above the base however the figure stands, such as a raised paw or a tail.
    RaisedFoot { at: At, above_mm: f32 },
    /// The repair with this number, counted from 1, took off a part.
    TookOff { repair: usize, length_mm: f32 },
    /// The repair with this number, counted from 1, finds nothing to work on any more.
    RepairWithoutEffect { repair: usize },
}

/// What "repair" has done.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Repaired {
    /// Number of repairs.
    pub count: usize,
    /// How many of them only showed up when the others were done.
    pub later: usize,
}

/// Everything about a project.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ProjectFacts {
    #[serde(flatten)]
    pub answers: Answers,
    pub name: String,
    #[schemars(with = "String")]
    pub created: Timestamp,
    /// The photos in use.
    pub photos: Vec<PhotoInUse>,
    pub models: Vec<Model>,
    /// Drafts of a 3D model from one of the photos, to choose from. As long as "make_drafts" works, more appear here.
    pub drafts: Vec<DraftFact>,
    pub recipe: Settings,
    /// What a person has decided about the colours.
    pub chosen_colours: Colours,
    /// The filaments that the person has, whichever project it is. None if they have never said it. Only they can change it.
    pub own_filaments: Option<Vec<NamedColour>>,
    /// The changes around the present state, the oldest first.
    pub history: Vec<HistoryEntry>,
    /// Number of changes before the present state, also of those that aren't in `history`.
    pub can_undo: usize,
    pub can_redo: usize,
    /// The last exports, the latest at the end.
    pub exports: Vec<Export>,
    /// Whether the files of the last export show another figure than the present one, or other colours. None if nothing was exported, or if
    /// an earlier version of the app did it.
    pub changed_since_export: Option<bool>,
    /// Id of the work that is making something for this project right now.
    pub work: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PhotoInUse {
    pub id: String,
    /// Name of the file it was copied from.
    pub original: String,
    /// Width and height.
    pub size_px: [u32; 2],
    /// Focal length as if taken with a 35 mm film camera, in mm.
    pub focal_35mm: Option<f32>,
    /// What was found in it.
    pub subjects: Vec<Subject>,
    /// What belongs to the figure: some of the subjects, or a cut-out of its own.
    pub cut_out: CutOut,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Subject {
    pub number: usize,
    /// Left, top, width and height.
    pub box_px: [u32; 4],
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Model {
    pub id: String,
    /// Name of the file it was copied from.
    pub original: String,
    /// Number of the draft that the app has made it from. `original` is the name of the photo then.
    pub draft: Option<u32>,
    pub in_use: bool,
}

/// Everything a person has decided about the figure.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Settings {
    pub placement: Placement,
    /// Height without the base.
    pub height_mm: f32,
    pub method: Method,
    pub repairs: Vec<RepairFact>,
    pub base: Base,
}

/// All projects, the last used first.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ProjectList {
    pub projects: Vec<ProjectLine>,
}

/// A project in short, or in a sentence why it can't be read.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum ProjectLine {
    Readable {
        project: String,
        name: String,
        #[schemars(with = "String")]
        changed: Timestamp,
        /// How it is, in a sentence.
        state: String,
        height_mm: f32,
        method: Method,
        has_model: bool,
        /// Number of drafts of a 3D model to choose from.
        drafts: usize,
        /// Whether it can be printed. None as long as the figure as it is now hasn't been made.
        passed: Option<bool>,
        /// Number of problems that spoil the print.
        problems: usize,
        warnings: usize,
        photo_answer: PhotoAnswer,
    },
    Damaged {
        project: String,
        problem: String,
    },
}

/// What "export" has written.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Exported {
    #[serde(flatten)]
    pub answers: Answers,
    /// The 3MF file, or the ZIP file for a print service that prints in colour, the STL file and the picture for approval.
    /// Their names say so if the figure didn't pass its check.
    pub files: [PathBuf; 3],
    /// The slicer that shows the figure now.
    pub opened_in: Option<&'static str>,
}

/// What "look" says about a raw model.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RawModel {
    /// Id of the project.
    pub project: String,
    /// Id of the model.
    pub model: String,
    pub triangles: usize,
}

impl Answers {
    /// Those of a project without a 3D model.
    pub fn without_model(id: &str, project: &Project, next: Next) -> Self {
        Self { next: vec![next], ..Self::of(id, project, None) }
    }

    /// `known` is None if the figure hasn't been made.
    pub fn of(id: &str, project: &Project, known: Option<&Known>) -> Self {
        Self {
            project: id.into(),
            figure: known.map(|known| known.slot.id().into()),
            print_check: known.map(PrintCheck::of),
            photo_answer: PhotoAnswer::of(project, known),
            photo_match: known.and_then(|known| PhotoMatch::of(known, project)),
            standing: known.map(|known| StandingFact::of(&known.facts.standing, &project.state().recipe)),
            colours: known.map(|known| ColoursFact::of(known, project)),
            on_purpose: known.map(|known| OnPurpose::of(known, project)),
            notes: known.map(notes).unwrap_or_default(),
            next: next(project, known),
            repaired: None,
        }
    }
}

impl PrintCheck {
    fn of(known: &Known) -> Self {
        let (report, stand) = (&known.facts.report, &known.facts.stand);
        let problems = known.problems().into_iter().map(|(id, finding)| Problem {
            id,
            kind: finding.kind.clone(),
            severity: finding.severity,
            at: finding.at.into(),
            repair: finding.suggestion.map(|cure| CureFact::of(cure, stand)),
        });
        Self {
            passed: report.passed,
            method: report.method,
            size_with_base_mm: report.size.into(),
            base_top_mm: known.facts.base_top,
            volume_mm3: report.volume,
            thinnest_leg: report
                .thinnest_leg
                .map(|(diameter_mm, at)| ThinnestLeg { diameter_mm, at: at.into() }),
            accuracy_mm: report.accuracy,
            problems: problems.collect(),
            warnings: known.warnings(),
        }
    }
}

impl StandingFact {
    /// `recipe` is the one that it was made from.
    pub fn of(standing: &Standing, recipe: &Recipe) -> Self {
        let Standing { feet, is_flat, tipped_degrees, base, name } = standing;
        let feet = feet.iter().map(|foot| FootFact {
            at: foot.at.into(),
            gap_mm: foot.gap,
            state: foot.state,
            over_mm: foot.over,
            leg_mm: foot.longer,
        });
        Self {
            feet: feet.collect(),
            is_flat: *is_flat,
            tipped_degrees: *tipped_degrees,
            base: base.as_ref().map(|base| BaseFact {
                length_mm: base.length,
                width_mm: base.width,
                thickness_mm: base.thickness,
                middle: base.middle.into(),
                rim: base.rim.iter().map(|&place| place.into()).collect(),
            }),
            name: name.as_ref().map(|name| NameFact {
                letter_mm: name.letter,
                smallest_letter_mm: name.smallest,
                length_mm: name.length,
                relief_mm: name.relief,
                turn: name.turn,
                at_mm: name.at.into(),
                corners: name.corners.map(Into::into),
                over_mm: name.over,
                is_covered: name.is_covered,
            }),
            by_hand: recipe.by_hand(),
        }
    }
}

impl ColoursFact {
    fn of(known: &Known, project: &Project) -> Self {
        let filaments = &known.filaments;
        let standing = &known.facts.standing;
        let all_from = match known.facts.is_coloured {
            true => Some(AllFrom::Model),
            false => known.can_colour.then_some(AllFrom::Photo),
        };
        let to_make = all_from == Some(AllFrom::Photo) && !known.has_photo_colours;
        let from_photo = known.shown.clone().map(|Shown { photo, side, has_its_tone }| {
            let (shows, from) = side.map(|(share, from)| (share, from.to_array())).unzip();
            FromPhoto { photo, shows, from, is_matched: has_its_tone }
        });
        let id = known.slot.colours_id().into();
        let stand = &known.facts.stand;
        let of_place = |place: &Place| PlaceFact::of(place, stand.height_mm, Some(stand));
        let places = project.state().colours.places.iter();
        if let Some(chosen) = &known.full {
            let [base, name] = chosen.beside_full().map(NamedColour::of);
            let base = standing.base.as_ref().map(|_| base);
            let full = Some(FullFact { base, name: standing.name.as_ref().map(|_| name) });
            return Self {
                id,
                is_fine: true,
                full,
                all_from,
                to_make,
                from_photo,
                filaments: Vec::new(),
                figure: Vec::new(),
                is_suggestion: false,
                unused: Vec::new(),
                base: None,
                name: None,
                places: places.filter(|place| place.size.is_some()).map(of_place).collect(),
                cost: None,
            };
        }
        let number = |piece| filaments.of(piece) + 1;
        let share = |index: usize| known.spread.as_ref()?.shares.get(index).copied();
        let names = NamedColour::all(&filaments.colours.iter().flatten().copied().collect::<Vec<_>>());
        let named = |colour: Colour| names.iter().find(|named| named.colour == colour).cloned();
        let is_split = project.state().is_split();
        let is_known = !is_split || known.spread.is_some();
        let all = filaments.colours.iter().zip(filaments.shown()).enumerate().filter(|_| is_known);
        let is_suggestion = is_split && project.state().colours.filaments.is_none();
        let of_places = filaments.of_places().iter().map(|index| is_known.then_some(index + 1));
        let places = places.zip(of_places.chain(iter::repeat(None)));
        Self {
            id,
            is_fine: is_split,
            full: None,
            all_from,
            to_make,
            from_photo,
            filaments: all
                .map(|(index, (colour, shown))| FilamentFact {
                    colour: colour.and_then(named),
                    shown,
                    share: share(index),
                })
                .collect(),
            figure: (1..=filaments.of_figure().len()).filter(|_| is_known).collect(),
            is_suggestion,
            unused: if is_suggestion { Vec::new() } else { NamedColour::all(filaments.unused()) },
            base: standing.base.as_ref().map(|_| number(Piece::Base)),
            name: standing.name.as_ref().map(|_| number(Piece::Name)),
            places: places.map(|(place, filament)| PlaceFact { filament, ..of_place(place) }).collect(),
            cost: known.spread.as_ref().and_then(Spread::cost),
        }
    }
}

impl NamedColour {
    pub fn of(colour: Colour) -> Self {
        Self { colour, called: Called { name: ColourName::nearest(colour), number: 1 } }
    }

    /// A list of colours, each of which is in it once.
    pub fn all(colours: &[Colour]) -> Vec<Self> {
        colours.iter().zip(called(colours)).map(|(&colour, called)| Self { colour, called }).collect()
    }
}

impl CureFact {
    /// What helps against a problem of a figure that stands like this.
    fn of(cure: Cure, stand: &Stand) -> Self {
        match cure {
            Cure::Repair(repair) => Self::Repair(RepairFact::of(&repair, stand.height_mm, Some(stand))),
            Cure::Fit(part) => Self::Part(PartFact::Fit { part }),
            Cure::FitName(_) => Self::Part(PartFact::Fit { part: Part::Name }),
        }
    }
}

impl RepairFact {
    /// `height_mm` is the length that counts as 1 in the repair: [`Stand::height_mm`] if the figure has been made.
    pub fn of(repair: &Repair, height_mm: f32, stand: Option<&Stand>) -> Self {
        let place = |spot| stand.map(|stand| stand.place(spot).into());
        let mm = |share: f32| share * height_mm;
        match *repair {
            Repair::Remove { at } => Self::Remove { at: place(at) },
            Repair::Thicken { at, radius, by_mm, below_mm } => {
                Self::Thicken { at: place(at), radius_mm: mm(radius), amount_mm: by_mm, below_mm }
            }
            Repair::Smooth { at, radius, strength } => {
                Self::Smooth { at: place(at), radius_mm: mm(radius), strength }
            }
            Repair::CloseHole { at, radius } => Self::CloseHole { at: place(at), radius_mm: mm(radius) },
            Repair::CutFlat { height, .. } => Self::CutFlat { amount_mm: mm(height) },
        }
    }

    /// All repairs in this list, for the figure as it is now.
    pub fn all(repairs: &[Repair], project: &Project, known: Option<&Known>) -> Vec<Self> {
        let stand = known.map(|known| &known.facts.stand);
        let height = stand.map_or(project.state().recipe.height_mm, |stand| stand.height_mm);
        repairs.iter().map(|repair| Self::of(repair, height, stand)).collect()
    }
}

impl PhotoAnswer {
    pub fn of(project: &Project, known: Option<&Known>) -> Self {
        let known = match known {
            _ if project.photos_in_use().next().is_none() => return Self::NoPhoto,
            _ if project.compared_photos().is_empty() => return Self::NoSubject,
            None | Some(Known { photos: Photos::None | Photos::NotCompared, .. }) => {
                return Self::NotCompared;
            }
            Some(Known { photos: Photos::Failed(_), .. }) => return Self::Failed,
            Some(known) => known,
        };
        let up = match up_in_photos(known, project) {
            None => return Self::Unclear,
            Some(InPhoto { up, is_steep, .. }) => (!is_steep).then_some(up),
        };
        if up.is_some_and(|up| up != project.state().recipe.placement.up) {
            return Self::OtherSideUp;
        }
        let photos = known.photo_results().map(|(_, photo)| photo);
        let clear = photos.clone().filter(|photo| photo.verdict.is_clear());
        let largest = |is_sure| {
            let all = clear.clone().flat_map(|photo| &photo.differences).filter(|it| it.is_sure == is_sure);
            all.max_by(|a, b| a.size.total_cmp(&b.size)).map(Gap::of)
        };
        match largest(true) {
            Some(largest) => Self::Differs { largest },
            None => Self::Matches {
                within_mm: clear.clone().map(|photo| photo.error).fold(0.0, f32::max),
                may_differ: largest(false),
                unclear: photos.count() - clear.count(),
            },
        }
    }
}

impl Gap {
    fn of(place: &Difference) -> Self {
        Self { kind: place.kind, size_mm: place.size }
    }
}

impl PhotoMatch {
    fn of(known: &Known, project: &Project) -> Option<Self> {
        match &known.photos {
            Photos::None | Photos::NotCompared => None,
            Photos::Failed(photo) => {
                Some(Self::Failed { failed: no_subject_in(photo), photo: photo.clone() })
            }
            Photos::Compared { comparison, .. } => Some(Self::Compared {
                depth_checked: comparison.depth_checked,
                photos: known.photo_results().map(|(id, result)| PhotoFact::of(id, result, known)).collect(),
                turn_to_front: turn_to_front(known, project),
            }),
        }
    }
}

impl PhotoFact {
    fn of(id: &str, result: &PhotoResult, known: &Known) -> Self {
        let differences = result.differences.iter().map(|place| DifferenceFact {
            size: Gap::of(place),
            at: place.on_figure.into(),
            in_photo_px: place.in_photo.into(),
            is_sure: place.is_sure,
        });
        let seen = result.verdict.is_clear().then(|| InPhoto::of(result, &known.facts.stand));
        Self {
            photo: id.into(),
            verdict: result.verdict,
            measurement_error_mm: result.error,
            differences: differences.collect(),
            camera: seen.as_ref().map(|_| CameraFact::of(&result.camera)),
            up: seen.as_ref().map(|seen| seen.up),
            is_steep: seen.is_some_and(|seen| seen.is_steep),
        }
    }
}

impl CameraFact {
    fn of(camera: &Camera) -> Self {
        Self {
            from_world: camera.from_world.to_cols_array(),
            focal_px: camera.focal,
            center_px: camera.center.into(),
        }
    }
}

impl OnPurpose {
    pub fn of(known: &Known, project: &Project) -> Self {
        let recipe = &project.state().recipe;
        let has_worked = |index| !known.facts.notes.contains(&Note::RepairWithoutEffect { index });
        let repairs: Vec<_> =
            (0..).zip(&recipe.repairs).filter(|it| has_worked(it.0)).map(|it| it.1).collect();
        let count = |is_one: fn(&Repair) -> bool| repairs.iter().filter(|repair| is_one(repair)).count();
        let added =
            repairs.iter().map(|it| if let Repair::Thicken { by_mm, .. } = it { *by_mm } else { 0.0 });
        let has_base = known.facts.base_top > 0.0;
        Self {
            thickened: count(|repair| matches!(repair, Repair::Thicken { .. })),
            thickened_up_to_mm: added.fold(0.0, f32::max),
            taken_off: count(|repair| matches!(repair, Repair::Remove { .. })),
            smoothed: count(|repair| matches!(repair, Repair::Smooth { .. })),
            holes_closed: count(|repair| matches!(repair, Repair::CloseHole { .. })),
            cut_flat: count(|repair| matches!(repair, Repair::CutFlat { .. })),
            feet_up_to_mm: if has_base { recipe.method.limits().foot_boost } else { 0.0 },
            legs_up_to_mm: known.facts.stand.legs.iter().map(|leg| leg.longer.abs()).fold(0.0, f32::max),
        }
    }
}

fn notes(known: &Known) -> Vec<NoteFact> {
    let stand = &known.facts.stand;
    let place = |spot: Spot| stand.place(spot).into();
    let mm = |share: f32| share * stand.height_mm;
    let fact = |note: &Note| match *note {
        Note::LooseParts { count, at, length } => {
            let in_model = stand.place_in_model(at).into();
            NoteFact::LooseParts { count, at: place(at), in_model, length_mm: mm(length) }
        }
        Note::Levelled { degrees } => NoteFact::Levelled { degrees },
        Note::NotLevelled { degrees } => NoteFact::NotLevelled { degrees },
        Note::MadeUp { share, at } => NoteFact::MadeUp { share, at: place(at) },
        Note::FilledCavities { volume } => NoteFact::FilledCavities { volume_mm3: volume },
        Note::JoinedStrands { volume } => NoteFact::JoinedStrands { volume_mm3: volume },
        Note::LegsFitted { longer, shorter } => {
            NoteFact::LegsFitted { longer_mm: longer, shorter_mm: shorter }
        }
        Note::RaisedFoot { at, above } => NoteFact::RaisedFoot { at: place(at), above_mm: above },
        Note::TookOff { index, length } => NoteFact::TookOff { repair: index + 1, length_mm: mm(length) },
        Note::RepairWithoutEffect { index } => NoteFact::RepairWithoutEffect { repair: index + 1 },
    };
    known.facts.notes.iter().map(fact).collect()
}

/// How the figure stands in a photo.
pub(crate) struct InPhoto {
    /// The side of the raw model that is up in it.
    pub up: Up,
    /// The camera looks steeply down or up.
    pub is_steep: bool,
    /// From 0 to 1: how much the photo shows of what is above and below.
    certainty: f32,
}

impl InPhoto {
    fn of(result: &PhotoResult, stand: &Stand) -> Self {
        let camera = &result.camera;
        let certainty = height_in(camera).length();
        let up_in_photo = || camera.from_world.inverse().transform_vector3(Vec3::Y);
        let direction = if stands_in(camera) { Vec3::Z } else { up_in_photo() };
        Self { up: stand.side(direction), is_steep: certainty < STEEP, certainty }
    }
}

/// Below this, a camera looks steeply down or up. See [`height_in`].
const STEEP: f32 = 0.5;

/// Where up is in the picture of a camera, and how much of it one sees: a length from 0 to 1.
fn height_in(camera: &Camera) -> Vec2 {
    camera.from_world.transform_vector3(Vec3::Z).truncate()
}

/// Whether what a camera sees stands upright in its picture.
pub(crate) fn stands_in(camera: &Camera) -> bool {
    let up = height_in(camera);
    up.length() >= STEEP && up.y > 0.7 * up.length()
}

/// From where a camera looks, in degrees around the figure: 0 from the viewer's side.
pub(crate) fn seen_from(camera: &Camera) -> f32 {
    let place = camera.from_world.inverse().translation;
    place.x.atan2(-place.y).to_degrees()
}

/// The turn that shows a figure best to somebody who knows a photo of it. `from` is the side from where that was taken, in
/// degrees around the figure before it is turned, `size` its length along x and y then.
///
/// It is always a whole quarter: in between, the figure would stand askew on its base. A figure that is clearly longer than
/// wide shows its long side, unless the photo shows it from the head or the tail.
pub(crate) fn front_turn(from: f32, size: [f32; 2]) -> f32 {
    /// Chosen by eye.
    const LONG: f32 = 1.3;
    /// How far a photo from the head or the tail can be off, in degrees.
    const ENDS: f32 = 20.0;
    let [length, width] = size;
    // From where one looks at the long side.
    let long_side = if length > LONG * width {
        Some(0.0)
    } else if width > LONG * length {
        Some(90.0)
    } else {
        None
    };
    let nearer = long_side.map(|side: f32| side + 180.0 * ((from - side) / 180.0).round());
    let quarter = 90.0 * (from / 90.0).round();
    let side = nearer.filter(|side| (from - side).abs() < 90.0 - ENDS).unwrap_or(quarter);
    upright_angle(-side)
}

/// The same angle, above -180 and up to 180 degrees.
fn upright_angle(degrees: f32) -> f32 {
    180.0 - (180.0 - degrees).rem_euclid(360.0)
}

/// How the figure stands in the photos, if they tell. An outline fits a photo just as well when the figure lies down, but
/// then the camera has to be turned over too.
pub(crate) fn up_in_photos(known: &Known, project: &Project) -> Option<InPhoto> {
    let clear = known.photo_results().filter(|(_, result)| result.verdict.is_clear());
    // One photo that shows the figure as it stands is enough. Another one can have been taken with a turned camera.
    let is_as_it_stands = |it: &InPhoto| !it.is_steep && it.up == project.state().recipe.placement.up;
    clear
        .map(|(_, result)| InPhoto::of(result, &known.facts.stand))
        .max_by(|a, b| is_as_it_stands(a).cmp(&is_as_it_stands(b)).then(a.certainty.total_cmp(&b.certainty)))
}

/// How to turn the figure if the photo shows another side of it than the one that faces the viewer.
pub(crate) fn turn_to_front(known: &Known, project: &Project) -> Option<TurnToFront> {
    let placement = &project.state().recipe.placement;
    let is_as_it_stands =
        up_in_photos(known, project).is_some_and(|it| !it.is_steep && it.up == placement.up);
    let (id, result) = known.photo_results().find(|(_, result)| result.verdict.is_clear())?;
    let from = seen_from(&result.camera);
    let turn = front_turn(from - placement.turn, known.facts.length_and_width);
    let is_far_off = upright_angle(turn - placement.turn).abs() > 45.0;
    (is_as_it_stands && is_far_off).then(|| TurnToFront { photo: id.into(), from, turn })
}

/// Files, settings, history and answers of a project. `work` is going on for it right now.
pub(crate) fn project(
    answers: Answers,
    project: &Project,
    known: Option<&Known>,
    drafts: Vec<DraftFact>,
    own_filaments: Option<&[Colour]>,
    work: Option<String>,
) -> ProjectFacts {
    let state = project.state();
    let photos = project.photos_in_use().map(|(photo, cut_out)| PhotoInUse {
        id: photo.id.clone(),
        original: photo.original.clone(),
        size_px: photo.size,
        focal_35mm: photo.focal_35mm,
        subjects: (1..).zip(&photo.subjects).map(|(number, it)| Subject { number, box_px: *it }).collect(),
        cut_out: cut_out.clone(),
    });
    let models = project.models.iter().map(|model| Model {
        id: model.id.clone(),
        original: model.original.clone(),
        draft: model.made_from.as_ref().map(|from| from.draft),
        in_use: state.model.as_ref() == Some(&model.id),
    });
    let recipe = &state.recipe;
    ProjectFacts {
        answers,
        name: project.name.clone(),
        created: project.created,
        photos: photos.collect(),
        models: models.collect(),
        drafts,
        recipe: Settings {
            placement: recipe.placement.clone(),
            height_mm: recipe.height_mm,
            method: recipe.method,
            repairs: RepairFact::all(&recipe.repairs, project, known),
            base: recipe.base.clone(),
        },
        chosen_colours: state.colours.clone(),
        own_filaments: own_filaments.map(NamedColour::all),
        history: history::entries(project, known),
        can_undo: project.position,
        can_redo: project.history.len() - 1 - project.position,
        exports: project.exports[project.exports.len().saturating_sub(NEAR)..].to_vec(),
        changed_since_export: project.changed_since_export(),
        work,
    }
}

/// The facts as they are sent. Numbers are rounded to thousandths, because further digits only cost the reader time. Only
/// a camera has to be exact, because the figure is laid over the photo with it, and so has a way that moves the whole figure.
pub(crate) fn data(facts: impl Serialize) -> Value {
    rounded(json!(facts))
}

fn rounded(value: Value) -> Value {
    match value {
        Value::Number(n) if n.is_f64() => json!(n.as_f64().map(|n| (n * 1000.0).round() / 1000.0)),
        Value::Array(values) => values.into_iter().map(rounded).collect(),
        Value::Object(entries) => {
            let exact = |name: &str| ["camera", "way"].contains(&name);
            let entries = entries.into_iter();
            entries.map(|(k, value)| if exact(&k) { (k, value) } else { (k, rounded(value)) }).collect()
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::glam::{Affine3A, Quat, vec3};

    use super::*;
    use crate::operations::Operation;

    #[test]
    fn a_repair_is_named_like_its_operation() {
        let stand = crate::tests::upright(70.0, 0.0, Vec3::ZERO);
        let at = Spot { x: 0.1, y: 0.0, z: 0.5 };
        for suggested in [
            Repair::Remove { at },
            Repair::Thicken { at, radius: 0.1, by_mm: 0.4, below_mm: None },
            Repair::Smooth { at, radius: 0.1, strength: 0.5 },
            Repair::CloseHole { at, radius: 0.1 },
            Repair::CutFlat { height: 0.1, up: None },
        ] {
            let mut input = data(RepairFact::of(&suggested, 70.0, Some(&stand)));
            input["project"] = "luna".into();
            let Ok(Operation::RepairFigure(input)) = Operation::parse("repair", input) else {
                panic!("{suggested:?}")
            };
            let in_mm = [input.radius_mm, input.amount_mm].into_iter().flatten().collect::<Vec<_>>();
            assert!(in_mm.iter().all(|mm| [7.0, 0.4].contains(mm)), "{input:?}");
        }
    }

    #[test]
    fn a_long_figure_shows_its_long_side() {
        let turned = |size| [15.0, 29.0, 30.0, 49.0, 59.0, 77.0, 90.0].map(|from| front_turn(from, size));
        assert_eq!(turned([80.0, 30.0]), [0.0, 0.0, 0.0, 0.0, 0.0, -90.0, -90.0]);
        // One that is about as wide as long shows the side of the photo.
        assert_eq!(turned([80.0, 70.0]), [0.0, 0.0, 0.0, -90.0, -90.0, -90.0, -90.0]);
        // Lying across, its long sides are on the left and on the right.
        assert_eq!(turned([30.0, 80.0]), [0.0, -90.0, -90.0, -90.0, -90.0, -90.0, -90.0]);
        let back = [-15.0, -80.0, -100.0, -115.0, 175.0].map(|from| front_turn(from, [80.0, 30.0]));
        assert_eq!(back, [0.0, 90.0, 90.0, 180.0, 180.0]);
    }

    /// The browser lays the figure over the photo with nothing but these numbers.
    #[test]
    fn the_numbers_of_a_camera_lead_to_the_same_pixels() {
        let camera = Camera {
            from_world: Affine3A::from_translation(vec3(3.0, -40.0, -200.0))
                * Affine3A::from_quat(Quat::from_rotation_x(-1.1) * Quat::from_rotation_z(0.7)),
            focal: 2811.7,
            center: Vec2::new(1512.3, 2016.8),
        };
        let sent = json!({"camera": CameraFact::of(&camera)});
        let read = &data(&sent)["camera"];
        let number = |value: &Value| value.as_f64().unwrap() as f32;
        let m: Vec<f32> = read["from_world"].as_array().unwrap().iter().map(number).collect();
        for place in [Vec3::ZERO, vec3(20.0, -8.0, 70.0), vec3(-31.0, 12.5, 4.0)] {
            let [x, y, z] = [0, 1, 2]
                .map(|row| m[row] * place.x + m[3 + row] * place.y + m[6 + row] * place.z + m[9 + row]);
            let scale = number(&read["focal_px"]) / -z;
            let center = [0, 1].map(|i| number(&read["center_px"][i]));
            let pixel = Vec2::new(center[0] + x * scale, center[1] - y * scale);
            let (expected, _) = camera.project(place).unwrap();
            assert!(pixel.distance(expected) < 0.01, "{pixel} is not {expected}");
        }
    }
}
