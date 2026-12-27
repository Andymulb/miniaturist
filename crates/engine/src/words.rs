//! What the app found, in sentences. Nothing here goes beyond what the print check and the comparison say.

use std::iter;

use jiff::{Timestamp, tz::TimeZone};
use miniaturist_colours::{
    Called, Colour, ColourName, Colours, Cost, MOST_FILAMENTS, Source, Spread, called,
};
use miniaturist_compare::{Difference, Kind, PhotoResult, Verdict};
use miniaturist_figure::{
    Base, BaseShape, Cure, Figure, Finding, FindingKind, FootState, Method, NamePlan, Note, Part, Piece,
    Placement, PrintReport, Recipe, Repair, Severity, Stand, Standing, Up, WIDEST_OPENING,
};
use miniaturist_geometry::glam::Vec3;
use serde_json::{Value, json};

use crate::{
    ai::{DINOV3_LICENCE, gigabytes},
    cache::Facts,
    facts::{InPhoto, OnPurpose, PhotoAnswer, TurnToFront, turn_to_front, up_in_photos},
    finished::{Known, Photos},
    next::advice,
    operations::Language,
    photo_colours::Shown,
    project::{Project, now},
    work::{Doing, Progress},
};

/// A length, to a tenth of a millimetre.
pub(crate) fn mm(length: f32) -> String {
    format!("{} mm", number(length))
}

/// A volume in mm³, a large one in cm³.
fn volume(mm3: f64) -> String {
    if mm3 < 1000.0 {
        format!("{} mm³", number(mm3 as f32))
    } else {
        format!("{} cm³", number((mm3 / 1000.0) as f32))
    }
}

/// A number with one decimal place, or none if that is 0.
pub(crate) fn number(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    // Adding 0 turns -0 into 0.
    format!("{}", rounded + 0.0)
}

pub(crate) fn place(at: Vec3) -> String {
    format!("[{}]", at.to_array().map(number).join(", "))
}

/// Two lengths in mm to the right and to the back.
pub(crate) fn pair(by: impl Into<[f32; 2]>) -> String {
    format!("[{}] mm", by.into().map(number).join(", "))
}

/// How a figure is tipped by hand. None if it isn't.
pub(crate) fn tips(placement: &Placement) -> Option<String> {
    let tips = [(placement.tip_lengthwise, "lengthwise"), (placement.tip_sideways, "sideways")];
    let told =
        tips.iter().filter(|(tip, _)| *tip != 0.0).map(|(tip, way)| format!("{}° {way}", number(*tip)));
    let told: Vec<_> = told.collect();
    (!told.is_empty()).then(|| format!("by {}", told.join(" and ")))
}

/// From where a name is read that is turned like this.
pub(crate) fn read_from(turn: f32) -> String {
    match turn {
        0.0 => "from the front".into(),
        90.0 => "from the right".into(),
        -90.0 => "from the left".into(),
        180.0 | -180.0 => "from the back".into(),
        turn => format!("from {}°", number(turn)),
    }
}

/// What letting the app set a part by itself again does, or what it did.
pub(crate) fn fitted(part: Part, is_done: bool) -> &'static str {
    match (part, is_done) {
        // Both forms are the same.
        (Part::Stand, _) => "set the figure on its feet",
        (Part::Base, true) => "made the base fit",
        (Part::Base, false) => "make the base fit",
        (Part::Name, true) => "made the name fit",
        (Part::Name, false) => "make the name fit",
    }
}

/// Texts below each other, without the empty ones.
pub(crate) fn lines(texts: impl IntoIterator<Item = String>) -> String {
    texts.into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Things in a row, for example "photo-1, photo-2".
pub(crate) fn list(things: impl IntoIterator<Item = impl ToString>) -> String {
    let things: Vec<_> = things.into_iter().map(|thing| thing.to_string()).collect();
    if things.is_empty() { "none".into() } else { things.join(", ") }
}

/// A text with a full stop at its end. The messages of other parts of the app come with and without one.
pub(crate) fn sentence(text: impl ToString) -> String {
    let text = text.to_string();
    if text.ends_with('.') { text } else { text + "." }
}

/// The word that the list of operations uses for a value, for example "oval".
pub(crate) fn word(value: impl serde::Serialize) -> String {
    match json!(value) {
        Value::String(word) => word,
        other => other.to_string(),
    }
}

/// The day where the user is, for example "3 January 2027".
pub(crate) fn day(time: Timestamp) -> String {
    time.to_zoned_datetime(TimeZone::system()).strftime("%-d %B %Y").to_string()
}

/// Day and time where the user is.
pub(crate) fn day_and_time(time: Timestamp) -> String {
    time.to_zoned_datetime(TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string()
}

/// The end of a sentence about another model.
pub(crate) fn without_repairs(were_there: bool) -> &'static str {
    if were_there { ", without the repairs of the one before" } else { "" }
}

/// What work is busy with and, if it takes minutes, how far it is.
pub(crate) fn doing(doing: Doing, progress: Option<&Progress>) -> String {
    let what = match doing {
        Doing::Starting => "starting",
        Doing::Waiting => "waiting for other work",
        Doing::ReadingPhotos => "reading the files and cutting out the subjects",
        Doing::ReadingModel => "reading the 3D model",
        Doing::Standing => "setting the model upright",
        Doing::Closing => "closing the model to a solid body",
        Doing::Repairing => "applying the repairs",
        Doing::Surface => "working out the surface",
        Doing::Base => "adding base and name",
        Doing::Checking => "checking whether it can be printed",
        Doing::Comparing => "comparing the figure with the photos",
        Doing::Drawing => "drawing pictures",
        Doing::Colouring => "colouring the figure",
        Doing::LoadingAiModel => "loading the AI model",
        Doing::Drafting => "making drafts",
        Doing::Finishing => "making the finished 3D model",
        Doing::MakingColours => "making the colours from the photo",
        Doing::Saving => "saving",
    };
    let Some(Progress { done, of, draft, last_draft, seconds_left }) = progress else { return what.into() };
    let percent = 100 * done / (*of).max(1);
    let so_far = match (draft, last_draft) {
        (Some(draft), Some(last)) => format!("making draft {draft} of {last}, {percent} % done"),
        (Some(draft), None) => format!("{what} from draft {draft}, {percent} % done"),
        _ if doing == Doing::LoadingAiModel => {
            format!("{what}, {:.1} of {}", *done as f64 / 1e9, gigabytes(*of))
        }
        _ => format!("{what}, {percent} % done"),
    };
    match seconds_left {
        Some(seconds) => format!("{so_far}, about {}", more_minutes(*seconds)),
        None => so_far,
    }
}

fn more_minutes(seconds: u32) -> String {
    match seconds.div_ceil(60) {
        1 => "1 more minute".into(),
        minutes => format!("{minutes} more minutes"),
    }
}

/// What a person has to know before the AI model is loaded.
pub(crate) fn ai_model(bytes: u64, with_licence: bool) -> String {
    if !with_licence {
        let size = gigabytes(bytes);
        return format!(
            "For the colours from a photo, Miniaturist needs a further part of its AI model. It is loaded only once: {size}."
        );
    }
    format!(
        "To make 3D models from photos, Miniaturist needs its AI model. It is loaded only once: {}. It includes DINOv3 by \
         Meta. Whoever loads it accepts its licence ({DINOV3_LICENCE}). Meta doesn't allow its use for weapons, military, \
         nuclear or espionage purposes.",
        gigabytes(bytes)
    )
}

pub(crate) fn method(method: Method) -> &'static str {
    match method {
        Method::Filament04 => "filament, 0.4 mm nozzle",
        Method::Filament02 => "filament, 0.2 mm nozzle",
        Method::PrintService => "powder print",
    }
}

/// First part of a problem's id.
pub(crate) fn problem_id(kind: &FindingKind) -> &'static str {
    match kind {
        FindingKind::FootHangs { .. } => "foot-hangs",
        FindingKind::NotOnFeet => "not-on-feet",
        FindingKind::BesideBase { .. } => "beside-base",
        FindingKind::NameOverEdge { .. } => "name-over-edge",
        FindingKind::NameCovered => "name-covered",
        FindingKind::Topples { .. } => "topples",
        FindingKind::HiddenCavity { .. } => "hidden-cavity",
        FindingKind::ThinLeg { .. } => "thin-leg",
        FindingKind::ThinPart { .. } => "thin-part",
    }
}

/// What the figure stands on.
fn ground(standing: &Standing) -> &'static str {
    if standing.base.is_some() { "base" } else { "ground" }
}

fn problem(kind: &FindingKind, standing: &Standing) -> String {
    match kind {
        FindingKind::FootHangs { feet: 1, gap } => {
            format!("1 foot hangs {} above the {}", mm(*gap), ground(standing))
        }
        FindingKind::FootHangs { feet, gap } => {
            format!("{feet} feet hang in the air, up to {} above the {}", mm(*gap), ground(standing))
        }
        FindingKind::NotOnFeet => {
            "it doesn't stand on its feet. Tip it by hand (change_settings), or take another \
                                   draft or 3D model"
                .into()
        }
        FindingKind::BesideBase { feet, over } => {
            let what = match feet {
                0 => "the figure reaches".into(),
                1 => "1 foot reaches".into(),
                feet => format!("{feet} feet reach"),
            };
            format!("{what} {} over the edge of the base", mm(*over))
        }
        FindingKind::NameOverEdge { over } => {
            format!("the name reaches {} over the edge, and that part is cut off", mm(*over))
        }
        FindingKind::NameCovered => "the figure stands on the name".into(),
        FindingKind::Topples { degrees } if *degrees > 0.0 => {
            format!("it falls over when it is tipped by {}°", number(*degrees))
        }
        FindingKind::Topples { .. } => "it falls over: its centre of mass isn't above its footprint".into(),
        FindingKind::HiddenCavity { volume: inside } => format!(
            "there is a hollow space of {} inside, without an opening wider than {}",
            volume(*inside),
            mm(WIDEST_OPENING)
        ),
        FindingKind::ThinLeg { diameter, wanted, height } => {
            let [thick, height, wanted] = [*diameter, *height, *wanted].map(mm);
            // Rounded, both can be the same.
            let just_under = if thick == wanted { "just under " } else { "" };
            format!("a leg is {just_under}{thick} thick at {height} above the base and should have {wanted}")
        }
        FindingKind::ThinPart { length, volume: of_part, wanted } => format!(
            "a part of {} length and {} is thinner than {}",
            mm(*length),
            volume(*of_part),
            mm(*wanted)
        ),
    }
}

/// Size, print method and base.
pub(crate) fn settings(recipe: &Recipe) -> String {
    let Base { shape, height_mm, margin_mm, sink_mm, name, font, .. } = &recipe.base;
    let Base { length_mm, width_mm, move_mm, letter_mm, name_turn, name_at_mm, relief_mm, .. } = recipe.base;
    // Only what somebody has set.
    let in_a_row =
        |set: &[Option<String>]| set.iter().flatten().map(|it| format!(", {it}")).collect::<String>();
    let placement = &recipe.placement;
    let name = if name.is_empty() { "no name".into() } else { format!("\"{name}\" in {}", word(font)) };
    let tipped = tips(placement).map(|tips| format!(", tipped {tips} by hand")).unwrap_or_default();
    let base = match shape {
        BaseShape::None => "no base".into(),
        shape => format!(
            "{} base of {} (margin {}, sink {}{}) with {name}{}",
            word(shape),
            mm(*height_mm),
            mm(*margin_mm),
            mm(*sink_mm),
            in_a_row(&[
                length_mm.map(|length| format!("length {}", mm(length))),
                width_mm.map(|width| format!("width {}", mm(width))),
                (move_mm != [0.0; 2]).then(|| format!("moved by {}", pair(move_mm))),
            ]),
            in_a_row(&[
                letter_mm.map(|letter| format!("letters {} high", mm(letter))),
                name_turn.map(|turn| format!("read {}", read_from(turn))),
                name_at_mm.map(|at| format!("its middle at {}", pair(at))),
                relief_mm.map(|relief| format!("raised by {}", mm(relief))),
            ])
        ),
    };
    let up = match placement.up {
        Up::Z => String::new(),
        up => format!(", with the {} side of the model up", word(up)),
    };
    let tilt = if placement.level { "" } else { ", with the tilt of the model" };
    format!(
        "Settings: {} high, {}, turned to {}°{up}{tilt}{tipped}, {base}.",
        mm(recipe.height_mm),
        method(recipe.method),
        number(placement.turn)
    )
}

/// The repairs of a recipe. Their places are only known in mm if the figure has been made.
pub(crate) fn repairs(recipe: &Recipe, stand: Option<&Stand>) -> String {
    let count = recipe.repairs.len();
    match stand {
        _ if count == 0 => String::new(),
        None => format!("Repairs: {count}."),
        Some(stand) => {
            let one = |r| format!("- {}", repair(r, stand, true));
            format!("Repairs:\n{}", lines(recipe.repairs.iter().map(one)))
        }
    }
}

/// What a repair does, for a figure that stands like this, or what it did.
pub(crate) fn repair(repair: &Repair, stand: &Stand, is_done: bool) -> String {
    let around = |at, radius: f32| {
        format!("around {} with a reach of {}", place(stand.place(at)), mm(radius * stand.height_mm))
    };
    let (does, did, what) = match *repair {
        Repair::Remove { at } => ("take", "took", format!("off the thin part at {}", place(stand.place(at)))),
        // Of several at one place, only the one that adds most counts. So it is never told as if on top of another.
        Repair::Thicken { at, radius, by_mm, below_mm } => {
            let thicker = |upto| {
                let by = mm(by_mm);
                format!("it {upto}{by} thicker than the raw model on each side {}", around(at, radius))
            };
            let what = match below_mm {
                None => thicker(""),
                Some(below) => {
                    let was = if is_done { "was" } else { "is" };
                    format!("{}, but only where it {was} thinner than {}", thicker("up to "), mm(below))
                }
            };
            ("make", "made", what)
        }
        Repair::Smooth { at, radius, strength } => (
            "smooth",
            "smoothed",
            format!("the surface with strength {} {}", number(strength), around(at, radius)),
        ),
        Repair::CloseHole { at, radius } => ("close", "closed", format!("the hole {}", around(at, radius))),
        Repair::CutFlat { height, .. } => {
            ("cut", "cut", format!("the underside flat at {}", mm(height * stand.height_mm)))
        }
    };
    format!("{} {what}", if is_done { did } else { does })
}

/// Why a repair has no effect.
pub(crate) fn no_effect(repair: &Repair, stand: &Stand) -> String {
    let (what, at) = match *repair {
        Repair::Remove { at } => ("part thin enough to take off", at),
        Repair::Thicken { at, .. } | Repair::Smooth { at, .. } => ("surface to work on", at),
        Repair::CloseHole { at, .. } => ("hole to close", at),
        Repair::CutFlat { .. } => return "there is nothing to cut off".into(),
    };
    format!("there is no {what} at {}", place(stand.place(at)))
}

/// Where the figure's surface is if a place clearly lies beside it. Places on the base don't count.
pub(crate) fn beside(at: Vec3, figure: &Figure) -> Option<String> {
    let nearest = figure.nearest(at);
    let distance = at.distance(nearest);
    (distance > 1.0 && at.z > figure.base_top).then(|| {
        let [at, nearest] = [at, nearest].map(place);
        format!("{at} isn't on the surface. The nearest place on it is {nearest}, {} away.", mm(distance))
    })
}

/// Size of the finished figure, as measured.
pub(crate) fn size(facts: &Facts) -> String {
    let base = if facts.base_top > 0.0 { " with its base" } else { "" };
    format!("{} mm{base}", facts.report.size.to_array().map(number).join(" x "))
}

/// The answer to "Can it be printed?" in a few words.
pub(crate) fn print_check(report: &PrintReport) -> String {
    let fails = report.findings.iter().filter(|f| f.severity == Severity::Fails).count();
    let warnings = report.findings.len() - fails;
    let count = |n: usize, word: &str| match n {
        0 => String::new(),
        1 => format!(", 1 {word}"),
        n => format!(", {n} {word}s"),
    };
    let result = if report.passed { "passed" } else { "NOT passed" };
    format!("{result}{}{}", count(fails, "problem"), count(warnings, "warning"))
}

/// Why the photos couldn't be compared with the figure.
pub(crate) fn no_subject_in(photo: &str) -> String {
    format!("the cut-out of {photo} shows no subject")
}

/// The answer to "Does it match the photo?" in a few words.
pub(crate) fn photo_match(known: &Known, project: &Project) -> String {
    let comparison = match &known.photos {
        Photos::None => return "Not checked: there is no photo with a cut-out.".into(),
        Photos::NotCompared => return "Not checked yet.".into(),
        Photos::Failed(photo) => return sentence(format!("Not checked: {}", no_subject_in(photo))),
        Photos::Compared { comparison, .. } => comparison,
    };
    let from_where = |ids: &[&str]| match ids {
        [_] if comparison.photos.len() == 1 => "from where the photo was taken".into(),
        [id] => format!("from where {id} was taken"),
        ids => format!("from where {} were taken", list(ids)),
    };
    let clear = known.photo_results().filter(|(_, photo)| photo.verdict.is_clear());
    let seen = clear.map(|(id, photo)| format!("{}, {}", from_where(&[id]), outline(photo)));
    let seen: Vec<_> = seen.collect();

    let mut sentences = Vec::new();
    if !seen.is_empty() {
        // In one sentence, so that nobody passes on the first half alone.
        let unchecked = if comparison.depth_checked { "details" } else { "depth and details" };
        sentences.push(format!("Seen {}; {unchecked} inside the outline are not checked.", seen.join("; ")));
        match up_in_photos(known, project) {
            Some(InPhoto { is_steep: true, .. }) => {
                sentences.push("It only fits a photo taken from straight above or below.".into());
            }
            Some(InPhoto { up, .. }) if up != project.state().recipe.placement.up => {
                sentences.push("Another side is up in the photo.".into());
            }
            _ => {}
        }
        let repairs = &project.state().recipe.repairs;
        if repairs.iter().any(|repair| matches!(repair, Repair::Thicken { .. })) {
            sentences.push("What was thickened on purpose isn't counted.".into());
        }
    }
    let unclear = [
        (
            Verdict::NoFit,
            "the outline fits well from no side. Either too little of the subject can be seen, the cut-out is wrong, the \
             photo shows something else, or the figure has other proportions.",
        ),
        (Verdict::SeveralPlaces, "the outline fits about equally well from several sides."),
    ];
    for (verdict, why) in unclear {
        let ids = known.photo_results().filter(|(_, photo)| photo.verdict == verdict).map(|(id, _)| id);
        let ids: Vec<_> = ids.collect();
        if !ids.is_empty() {
            sentences.push(format!("It is unclear {}, because {why}", from_where(&ids)));
        }
    }
    sentences.join(" ")
}

/// What a photo says about the outline: the largest difference, and what the figure may lack.
fn outline(photo: &PhotoResult) -> String {
    let (sure, guesses): (Vec<_>, Vec<_>) = photo.differences.iter().partition(|place| place.is_sure);
    let known = match sure[..] {
        [] => format!("the outline matches to within {}", mm(photo.error)),
        [only] => difference(only, photo.error),
        [largest, ..] => {
            format!("{}, the largest of {} differences", difference(largest, photo.error), sure.len())
        }
    };
    let and = if sure.is_empty() { "but" } else { "and" };
    let guess = guesses
        .first()
        .map(|guess| format!(", {and} {}, where the cut-out is unsure", difference(guess, photo.error)));
    known + &guess.unwrap_or_default()
}

fn difference(place: &Difference, error: f32) -> String {
    // Rounded, both can be the same.
    let just_over = if mm(place.size) == mm(error) { "just over " } else { "" };
    let (size, at) = (mm(place.size), self::place(place.on_figure));
    match (place.kind, place.is_sure) {
        (Kind::Missing, true) => format!("the figure lacks {just_over}{size} at {at}"),
        (Kind::Missing, false) => format!("the figure may lack {just_over}{size} at {at}"),
        (Kind::Extra, true) => format!("the figure has {just_over}{size} more than the photo shows at {at}"),
        (Kind::Extra, false) => {
            format!("the figure may have {just_over}{size} more than the photo shows at {at}")
        }
    }
}

/// The answer to "Does it match the photo?" in even fewer words. `None` if there is no clear answer.
pub(crate) fn in_a_word(known: &Known, project: &Project) -> Option<String> {
    Some(match PhotoAnswer::of(project, Some(known)) {
        PhotoAnswer::OtherSideUp => "another side is up in the photo".into(),
        PhotoAnswer::Differs { largest } => {
            format!("the outline differs from the photo by {}", mm(largest.size_mm))
        }
        PhotoAnswer::Matches { may_differ: Some(guess), .. } => {
            format!("the outline may differ from the photo by {}", mm(guess.size_mm))
        }
        PhotoAnswer::Matches { may_differ: None, within_mm, unclear } => {
            let but = match unclear {
                0 => String::new(),
                1 => ", but 1 photo is unclear".into(),
                n => format!(", but {n} photos are unclear"),
            };
            format!("the outline matches the photo to within {}{but}", mm(within_mm))
        }
        _ => return None,
    })
}

/// From where the picture for approval shows the figure, in degrees around it and from above: front left, front right, back
/// left and back right of the side where the name on the base is read. From a little above, that can be read.
pub(crate) fn approval_views(known: &Known) -> [(f32, f32); 4] {
    let front = known.facts.standing.name.as_ref().map_or(0.0, |name| name.turn);
    [-30.0, 30.0, 210.0, 150.0].map(|turn| (front + turn, 20.0))
}

/// The words in the picture for approval.
pub(crate) struct Captions {
    pub lines: Vec<String>,
    pub photo: &'static str,
    pub same_side: &'static str,
    /// The figure seen from the front left, front right, back left and back right.
    pub sides: [String; 4],
}

impl Captions {
    pub fn of(known: &Known, project: &Project, language: Language) -> Self {
        // It may be for somebody who has never seen the app.
        let (size, seen, day) = match language {
            Language::En => (
                format!("Size: {}", size(&known.facts)),
                in_a_word(known, project).map(|told| format!("Seen from the side of the photo, {told}.")),
                day(now()),
            ),
            Language::De => {
                let base = if known.facts.base_top > 0.0 { " mit Sockel" } else { "" };
                let size = known.facts.report.size.to_array().map(german).join(" × ");
                (format!("Größe: {size} mm{base}"), in_german(known, project), german_day(now()))
            }
        };
        let colours = colours_for_approval(known, language);
        let first = [Some(project.name.clone()), Some(size)].into_iter().chain(colours);
        let lines = first.chain([seen, Some(day)]).flatten().collect();
        let (photo, same_side, sides, guessed) = match language {
            Language::En => (
                "Photo",
                "The figure from the same side",
                ["Front left", "Front right", "Back left", "Back right"],
                ", colours guessed",
            ),
            Language::De => (
                "Foto",
                "Die Figur von derselben Seite",
                ["Vorn links", "Vorn rechts", "Hinten links", "Hinten rechts"],
                ", Farben geraten",
            ),
        };
        let mut views = approval_views(known).into_iter();
        let sides = sides.map(|side| {
            let is_guess = views
                .next()
                .zip(known.shown.as_ref())
                .is_some_and(|((turn, tilt), shown)| shown.is_guess(turn, tilt));
            format!("{side}{}", if is_guess { guessed } else { "" })
        });
        Self { lines, photo, same_side, sides }
    }
}

/// How much of the colours from a photo is a guess.
pub(crate) fn guess(shown: &Shown) -> String {
    match shown.side {
        Some((share, _)) => format!(
            "The photo shows {:.0} % of the figure{}. The other colours are a guess, and no shade is exact.",
            100.0 * share,
            if shown.has_its_tone { ", and the colours there are matched to it" } else { "" }
        ),
        None => format!(
            "The comparison didn't find the side that the photo shows. So all colours are a guess{}.",
            if shown.has_its_tone { "" } else { ", and they can be too dark" }
        ),
    }
}

/// The colours in the picture for approval, and that they aren't exact. Nothing as long as nobody has chosen one.
fn colours_for_approval(known: &Known, language: Language) -> [Option<String>; 2] {
    let told = match (&known.full, language) {
        (None, _) if known.filaments.is_open() => return [None, None],
        (None, _) => filaments(known, language),
        (Some(Colours { figure: Source::Photo(_), .. }), Language::En) => "as in the photo".into(),
        (Some(Colours { figure: Source::Photo(_), .. }), Language::De) => "wie auf dem Foto".into(),
        (Some(_), Language::En) => "as in the 3D model".into(),
        (Some(_), Language::De) => "wie im 3D-Modell".into(),
    };
    let (title, inexact) = match language {
        Language::En => ("Colours", "Printed colours look different from those on a screen."),
        Language::De => ("Farben", "Gedruckt sehen Farben anders aus als am Bildschirm."),
    };
    [Some(format!("{title}: {told}.")), Some(inexact.into())]
}

/// What [`in_a_word`] says, as a sentence in German.
fn in_german(known: &Known, project: &Project) -> Option<String> {
    let mm = |length| format!("{} mm", german(length));
    let told = match PhotoAnswer::of(project, Some(known)) {
        PhotoAnswer::OtherSideUp => "ist auf dem Foto eine andere Seite oben".into(),
        PhotoAnswer::Differs { largest } => {
            format!("weicht der Umriss um {} vom Foto ab", mm(largest.size_mm))
        }
        PhotoAnswer::Matches { may_differ: Some(guess), .. } => {
            format!("weicht der Umriss vielleicht um {} vom Foto ab", mm(guess.size_mm))
        }
        PhotoAnswer::Matches { may_differ: None, within_mm, unclear } => {
            let but = match unclear {
                0 => String::new(),
                1 => ", aber 1 Foto ist unklar".into(),
                n => format!(", aber {n} Fotos sind unklar"),
            };
            format!("passt der Umriss bis auf {} zum Foto{but}", mm(within_mm))
        }
        _ => return None,
    };
    Some(format!("Von der Seite des Fotos gesehen, {told}."))
}

/// A [`number`] as Germans write it.
fn german(value: f32) -> String {
    number(value).replace('.', ",")
}

fn german_day(time: Timestamp) -> String {
    const MONTHS: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let day = time.to_zoned_datetime(TimeZone::system());
    format!("{}. {} {}", day.day(), MONTHS[day.month() as usize - 1], day.year())
}

/// What the sentences of an answer are about. That comes first. Only those about printing name every warning, and only
/// those about photos the places that differ.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum About {
    Everything,
    Printing,
    Photos,
}

impl About {
    /// Whether a problem is told with its place. The others are only counted.
    pub fn names(self, finding: &Finding) -> bool {
        self == Self::Printing || finding.severity == Severity::Fails
    }
}

/// What was found, and what makes sense next.
pub(crate) fn report(project: &Project, known: &Known, about: About) -> [String; 4] {
    // Whoever reads what differs from the photo should know what a repair has changed.
    let on_purpose = match on_purpose(known, project) {
        text if text.is_empty() || about != About::Photos => String::new(),
        text => format!("Changed on purpose: {text}."),
    };
    [
        answers(known, project, about),
        on_purpose,
        notes_and_calls(known, project),
        advice(project, Some(known)),
    ]
}

/// What the figure shows other than the raw model, in a few words. Empty if nothing was changed.
pub(crate) fn on_purpose(known: &Known, project: &Project) -> String {
    let done = OnPurpose::of(known, project);
    let thickened = format!("thickened by up to {}", mm(done.thickened_up_to_mm));
    let kinds = [
        (done.thickened, &*thickened),
        (done.taken_off, "thin part taken off"),
        (done.smoothed, "smoothed"),
        (done.holes_closed, "hole closed"),
        (done.cut_flat, "cut flat"),
    ];
    let feet =
        (done.feet_up_to_mm > 0.0).then(|| format!("feet thickened by up to {}", mm(done.feet_up_to_mm)));
    let counted =
        kinds.iter().filter(|(count, _)| *count > 0).map(|(count, what)| format!("{count} x {what}"));
    let legs = (done.legs_up_to_mm > 0.0)
        .then(|| format!("legs up to {} longer or shorter, so that all feet stand", mm(done.legs_up_to_mm)));
    counted.chain(feet).chain(legs).collect::<Vec<_>>().join(", ")
}

/// The answers to both questions.
pub(crate) fn answers(known: &Known, project: &Project, about: About) -> String {
    let report = &known.facts.report;
    let how = format!("{}, measured to ±{}", method(report.method), mm(report.accuracy));
    let mut print = vec![format!("Print check ({how}): {}. {}", print_check(report), measured(&known.facts))];
    let problems = known.problems();
    let named = problems.iter().filter(|(_, finding)| about.names(finding));
    print.extend(named.map(|(id, finding)| found(id, finding, &known.facts)));
    let counted = report.findings.iter().filter(|finding| !about.names(finding));
    let counted = in_short(counted, &known.facts.standing);
    print.extend(counted.iter().map(|problems| format!("- {problems}")));
    if about != About::Photos {
        print.push(standing(&known.facts, &project.state().recipe.by_hand()));
    }

    let mut photos = vec![format!("Photo match: {}", photo_match(known, project))];
    if about == About::Photos {
        photos.extend(known.photo_results().filter_map(|(id, result)| differences(id, result)));
        photos.extend(other_side(known, project));
    }
    if about == About::Everything {
        print.push(colours(known, project));
    }
    let (first, second) = if about == About::Photos { (photos, print) } else { (print, photos) };
    lines(first.into_iter().chain(second))
}

/// The colours of the print, and what it costs to change filaments. Empty as long as nobody has chosen a colour.
fn colours(known: &Known, project: &Project) -> String {
    let guess = || known.shown.as_ref().map(guess).unwrap_or_default();
    let cost = || known.spread.as_ref().and_then(Spread::cost).map(|it| cost(&it)).unwrap_or_default();
    let sentences = |told: &[String]| {
        let told: Vec<_> = told.iter().filter(|told| !told.is_empty()).map(String::as_str).collect();
        told.join(" ")
    };
    if known.full.is_some() {
        let brightness = project.state().colours.brightness;
        let brightness = brightness.map(|it| format!("Brightness: {it}.")).unwrap_or_default();
        let colours = format!("Colours: {}.", print_colours(known));
        return sentences(&[colours, brightness, by_hand(known, project), guess()]);
    }
    if project.state().is_split() {
        const WAY_OUT: &str = "Soft fur turns into patches with few filaments; \
                               set_colours(full=true) prints all colours, at a print service.";
        let (colours, by_hand) = (in_filaments(known, project), by_hand(known, project));
        return sentences(&[colours, by_hand, no_room(known, project), cost(), WAY_OUT.into(), guess()]);
    }
    if known.filaments.is_open() {
        return String::new();
    }
    let standing = &known.facts.standing;
    let pieces = [
        (Piece::Figure, "figure", true),
        (Piece::Base, "base", standing.base.is_some()),
        (Piece::Name, "name", standing.name.is_some()),
    ];
    let filaments = called_filaments(known, Language::En);
    let told = filaments.iter().enumerate().map(|(index, name)| {
        let of =
            pieces.iter().filter(|(piece, _, is_there)| *is_there && known.filaments.of(*piece) == index);
        let of: Vec<_> = of.map(|(_, word, _)| *word).collect();
        let of = if filaments.len() == 1 { "everything".into() } else { format!("the {}", of.join(" and ")) };
        format!("{} {name} for {of}", index + 1)
    });
    sentences(&[format!("Colours: {}.", list(told)), cost()])
}

/// The places that somebody has coloured by hand.
fn by_hand(known: &Known, project: &Project) -> String {
    let stand = &known.facts.stand;
    let places = &project.state().colours.places;
    let in_filament = known.filaments.of_places().iter().copied().map(Some).chain(iter::repeat(None));
    let places = places.iter().zip(in_filament);
    let places = places.filter(|(place, _)| known.full.is_none() || place.size.is_some());
    let places = places.map(|(place, filament)| {
        let at = self::place(stand.place(place.at));
        let colour = match filament.and_then(|filament| nearest_to(place.colour, filament, known)) {
            Some(nearest) => format!("{} (instead of {})", colour(nearest), colour(place.colour)),
            None => colour(place.colour),
        };
        match place.size {
            Some(size) => format!("a dot of {} at {at} in {colour}", mm(size * stand.height_mm)),
            None => format!("the area at {at} in {colour}"),
        }
    });
    let places: Vec<_> = places.collect();
    if places.is_empty() { String::new() } else { format!("Coloured by hand: {}.", list(places)) }
}

/// The colour of the filament with this place in the list, if that has to do instead of the one that was chosen.
fn nearest_to(chosen: Colour, filament: usize, known: &Known) -> Option<Colour> {
    known.filaments.colours[filament].filter(|colour| *colour != chosen)
}

/// Says that the print has no room for some of the colours that were chosen. Empty if it has.
fn no_room(known: &Known, project: &Project) -> String {
    let Colours { base, name, places, .. } = &project.state().colours;
    let filaments = &known.filaments;
    let pieces = [(*base, Piece::Base), (*name, Piece::Name)];
    let pieces = pieces.into_iter().filter_map(|(colour, piece)| Some((colour?, filaments.of(piece))));
    let places = places.iter().map(|place| place.colour).zip(filaments.of_places().iter().copied());
    let is_short =
        pieces.chain(places).any(|(chosen, filament)| nearest_to(chosen, filament, known).is_some());
    if !is_short || known.full.is_some() {
        return String::new();
    }
    format!(
        "One print has at most {MOST_FILAMENTS} colours, so the nearest one of them stands in for any more."
    )
}

/// The filaments that a figure in several of them is printed with, and those of base and name.
fn in_filaments(known: &Known, project: &Project) -> String {
    let shares = known.spread.iter().flat_map(|spread| &spread.shares);
    let told = (1..).zip(called_filaments(known, Language::En)).zip(shares);
    // A corrected place can be so small.
    let percent = |share: f32| if share < 0.005 { "< 1 %".into() } else { format!("{:.0} %", 100.0 * share) };
    let told = told.map(|((number, name), &share)| match share {
        // Only base, name or a dot have it.
        0.0 => format!("{number} {name}"),
        _ => format!("{number} {name} {}", percent(share)),
    });
    let Standing { base, name, .. } = &known.facts.standing;
    let pieces = [("base", Piece::Base, base.is_some()), ("name", Piece::Name, name.is_some())];
    let pieces = pieces.into_iter().filter(|(_, _, is_there)| *is_there);
    let chosen = |piece| match piece {
        Piece::Base => project.state().colours.base,
        _ => project.state().colours.name,
    };
    let beside = pieces.map(|(word, piece, _)| {
        let filament = known.filaments.of(piece);
        let instead = chosen(piece).filter(|&chosen| nearest_to(chosen, filament, known).is_some());
        let instead = instead.map(|it| format!(" (instead of {})", colour(it))).unwrap_or_default();
        format!("the {word} is in {}{instead}", filament + 1)
    });
    let beside = beside.collect::<Vec<_>>().join(" and ");
    let beside = if beside.is_empty() { beside } else { format!("; {beside}") };
    let unused = match known.filaments.unused() {
        [_, ..] if project.state().colours.filaments.is_some() => {
            format!(" Chosen, but no area gets it: {}.", colours_in_words(known.filaments.unused()))
        }
        _ => String::new(),
    };
    format!("Colours: {} of the figure{beside}.{unused}", list(told))
}

fn cost(cost: &Cost) -> String {
    let Cost { changes, minutes, grams } = *cost;
    let time = match minutes / 60 {
        0 => format!("{minutes} minutes"),
        1 => "1 hour".into(),
        hours => format!("{hours} hours"),
    };
    let grams = grams.map(|grams| format!(" and {grams} g")).unwrap_or_default();
    format!("About {changes} filament changes: roughly {time}{grams} more.")
}

/// The colours of a print in a few words. Empty if it has a single one.
pub(crate) fn print_colours(known: &Known) -> String {
    let Some(full) = &known.full else {
        let is_single = known.filaments.colours.len() < 2;
        return if is_single { String::new() } else { filaments(known, Language::En) };
    };
    let Standing { base, name, .. } = &known.facts.standing;
    let [of_base, of_name] = full.beside_full().map(colour);
    let parts = [
        Some(match full.figure {
            Source::Photo(_) => "all colours from the photo for the figure".to_owned(),
            _ => "all colours of the 3D model for the figure".to_owned(),
        }),
        base.as_ref().map(|_| format!("{of_base} for the base")),
        name.as_ref().map(|_| format!("{of_name} for the name")),
    ];
    list(parts.into_iter().flatten())
}

/// The list of filaments with their numbers, for example "1 brown, 2 black".
pub(crate) fn filaments(known: &Known, language: Language) -> String {
    list((1..).zip(called_filaments(known, language)).map(|(number, name)| format!("{number} {name}")))
}

fn called_filaments(known: &Known, language: Language) -> Vec<String> {
    let colours = &known.filaments.colours;
    let mut names = called(&colours.iter().flatten().copied().collect::<Vec<_>>()).into_iter();
    let name = |colour: &Option<Colour>| match (colour.and_then(|_| names.next()), language) {
        (None, Language::En) => "any colour".into(),
        (None, Language::De) => "beliebig".into(),
        (Some(name), Language::En) => name.to_string(),
        (Some(Called { name, number: 1 }), Language::De) => german_colour(name).into(),
        (Some(Called { name, number }), Language::De) => format!("{} {number}", german_colour(name)),
    };
    colours.iter().map(name).collect()
}

fn german_colour(name: ColourName) -> &'static str {
    match name {
        ColourName::White => "Weiß",
        ColourName::Ivory => "Elfenbein",
        ColourName::Beige => "Beige",
        ColourName::LightGrey => "Hellgrau",
        ColourName::Grey => "Grau",
        ColourName::Black => "Schwarz",
        ColourName::Brown => "Braun",
        ColourName::DarkBrown => "Dunkelbraun",
        ColourName::Orange => "Orange",
        ColourName::Red => "Rot",
        ColourName::Yellow => "Gelb",
        ColourName::Green => "Grün",
        ColourName::LightBlue => "Hellblau",
        ColourName::Blue => "Blau",
        ColourName::Purple => "Lila",
        ColourName::Pink => "Rosa",
    }
}

/// The name of a colour. If that is only the nearest one, the colour itself stands beside it.
pub(crate) fn colour(colour: Colour) -> String {
    colours_in_words(&[colour])
}

/// A list of colours by their names.
pub(crate) fn colours_in_words(colours: &[Colour]) -> String {
    list(colours.iter().zip(called(colours)).map(|(&colour, called)| exact(colour, called)))
}

fn exact(colour: Colour, called: Called) -> String {
    if called.name.colour() == colour { called.to_string() } else { format!("{called} ({colour})") }
}

/// The filaments that the person has. Empty if they have never said it.
pub(crate) fn own_filaments(own: Option<&[Colour]>) -> String {
    let Some(own) = own else { return String::new() };
    format!("Filaments that the person has: {}. Choose among them.", colours_in_words(own))
}

/// How the figure stands, and its base and name as they are, whoever has set them.
fn standing(facts: &Facts, by_hand: &[Part]) -> String {
    let standing = &facts.standing;
    let Standing { feet, is_flat, base, name, .. } = standing;
    // What isn't well is told as a problem or as a note.
    let has_problem = facts.report.findings.iter().any(|finding| {
        let kind = &finding.kind;
        matches!(
            kind,
            FindingKind::FootHangs { .. } | FindingKind::NotOnFeet | FindingKind::BesideBase { .. }
        )
    });
    let has_other = feet.iter().any(|foot| foot.state != FootState::Stands);
    let stands = match is_flat {
        _ if has_problem => String::new(),
        true => format!("It stands flat on the {}.", ground(standing)),
        false if feet.is_empty() || has_other => String::new(),
        false => format!("All feet stand on the {}.", ground(standing)),
    };
    let base = base.as_ref().map(|base| {
        format!("Base: {} x {}, {} high.", number(base.length), mm(base.width), mm(base.thickness))
    });
    let name = name.as_ref().map(|NamePlan { letter, smallest, length, relief, turn, at, .. }| {
        format!(
            "Name: {} long, letters {} high (at least {}), raised by {}, read {}, its middle at {} from the middle of \
             the base.",
            mm(*length),
            mm(*letter),
            mm(*smallest),
            mm(*relief),
            read_from(*turn),
            pair(*at)
        )
    });
    let by_hand = by_hand.first().map(|first| {
        format!(
            "Set by hand: {}. set_base(automatic={}) lets the app do that again.",
            list(by_hand.iter().map(word)),
            word(first)
        )
    });
    let told = [Some(stands), base, name, by_hand].into_iter().flatten().filter(|text| !text.is_empty());
    told.collect::<Vec<_>>().join(" ")
}

/// Size and volume of the finished figure, and its thinnest leg unless a problem names one.
fn measured(facts: &Facts) -> String {
    let report = &facts.report;
    let is_known = report.findings.iter().any(|finding| matches!(finding.kind, FindingKind::ThinLeg { .. }));
    let leg = report
        .thinnest_leg
        .filter(|_| !is_known)
        .map(|(diameter, at)| format!(" The thinnest leg is {} thick, at {}.", mm(diameter), place(at)));
    format!("{} in a box of {}.{}", volume(report.volume), size(facts), leg.unwrap_or_default())
}

/// Problems in a few words. Those of the same kind are told together.
pub(crate) fn in_short<'a>(findings: impl Iterator<Item = &'a Finding>, standing: &Standing) -> Vec<String> {
    let kinds: Vec<_> = findings.map(|finding| &finding.kind).collect();
    kinds.chunk_by(|a, b| problem_id(a) == problem_id(b)).map(|kinds| together(kinds, standing)).collect()
}

fn together(kinds: &[&FindingKind], standing: &Standing) -> String {
    let count = kinds.len();
    match kinds {
        [FindingKind::ThinLeg { wanted, .. }, _, ..] => {
            let diameters = kinds.iter().filter_map(|kind| match kind {
                FindingKind::ThinLeg { diameter, .. } => Some(*diameter),
                _ => None,
            });
            let thinnest = mm(diameters.fold(*wanted, f32::min));
            format!("{count} places on the legs are thinner than {}, the thinnest {thinnest}", mm(*wanted))
        }
        [FindingKind::ThinPart { wanted, .. }, _, ..] => {
            format!("{count} parts are thinner than {}", mm(*wanted))
        }
        [FindingKind::HiddenCavity { volume: largest }, _, ..] => {
            format!("there are {count} hollow spaces inside, the largest of {}", volume(*largest))
        }
        _ => list(kinds.iter().map(|kind| problem(kind, standing))),
    }
}

fn found(id: &str, finding: &Finding, facts: &Facts) -> String {
    let warning = if finding.severity == Severity::Warning { " (warning)" } else { "" };
    let at = place(finding.at);
    let help = finding.suggestion.as_ref().map(|cure| match cure {
        Cure::Repair(r) => format!(" The repair \"fix\" would {}.", repair(r, &facts.stand, false)),
        Cure::Fit(part) => format!(" The repair \"fix\" would {}.", fitted(*part, false)),
        Cure::FitName(_) => format!(" The repair \"fix\" would {}.", fitted(Part::Name, false)),
    });
    format!(
        "- {id}{warning}: {}, at {at}.{}",
        problem(&finding.kind, &facts.standing),
        help.unwrap_or_default()
    )
}

/// All places where a photo and the figure differ.
fn differences(id: &str, photo: &PhotoResult) -> Option<String> {
    let all: Vec<_> = photo.differences.iter().map(|place| difference(place, photo.error)).collect();
    let is_sure = photo.differences.iter().all(|place| place.is_sure);
    let unsure = " Where the figure \"may\" differ, only some of the looks at the photo have shown it, so the cut-out \
                  may be wrong there. Look at these places in the picture.";
    (!all.is_empty()).then(|| {
        format!(
            "- {id}: {}. Up to {} could be an error of the measurement.{}",
            all.join("; "),
            mm(photo.error),
            if is_sure { "" } else { unsure }
        )
    })
}

/// How to turn the figure if the photo shows another side of it than the one that faces the viewer.
fn other_side(known: &Known, project: &Project) -> Option<String> {
    let TurnToFront { photo, from, turn } = turn_to_front(known, project)?;
    Some(format!(
        "- {photo} was taken from {from:.0}°. With change_settings(turn={turn:.0}), that side faces the viewer, where a \
         name on the base stands."
    ))
}

/// What happened on the way that a person should know.
pub(crate) fn notes(known: &Known, project: &Project) -> String {
    let repairs = &project.state().recipe.repairs;
    lines(known.facts.notes.iter().map(|it| note(it, repairs, &known.facts.stand, &known.facts.standing)))
}

/// The same, and what to call if it isn't wanted.
pub(crate) fn notes_and_calls(known: &Known, project: &Project) -> String {
    let repairs = &project.state().recipe.repairs;
    lines(known.facts.notes.iter().map(|it| {
        let call = match it {
            Note::Levelled { .. } => " change_settings(level=false) keeps the tilt of the raw model.",
            Note::RaisedFoot { .. } => {
                " If it should touch it, tip the figure, for example with change_settings(tip_lengthwise=5)."
            }
            _ => "",
        };
        note(it, repairs, &known.facts.stand, &known.facts.standing) + call
    }))
}

fn note(note: &Note, repairs: &[Repair], stand: &Stand, standing: &Standing) -> String {
    match *note {
        Note::LooseParts { count, at, length } => {
            let longest = format!("{} long, near {}", mm(length * stand.height_mm), place(stand.place(at)));
            match count {
                1 => format!(
                    "A loose part of the raw model was left out, {longest}. Only another model can bring it back."
                ),
                _ => format!(
                    "{count} loose parts of the raw model were left out, the longest one {longest}. Only another \
                     model can bring them back."
                ),
            }
        }
        Note::Levelled { degrees } => {
            let is_on_feet = standing.feet.iter().any(|foot| foot.state == FootState::Stands);
            let how = if is_on_feet { "on its feet" } else { "flat" };
            format!("The figure was tipped by {}° so that it stands {how}.", number(degrees))
        }
        Note::NotLevelled { degrees } => format!(
            "To stand flat, the figure would have to be tipped by {}°, so it was left as it is. It may lie on its side \
             or stand on its head.",
            number(degrees)
        ),
        Note::MadeUp { share, at } => format!(
            "At least {} % of the surface was missing in the raw model and is made up, the largest part near {}.",
            (100.0 * share).floor(),
            place(stand.place(at))
        ),
        Note::FilledCavities { volume: inside } => {
            format!("Hidden spaces of {} were filled.", volume(inside))
        }
        Note::JoinedStrands { volume: between } => format!(
            "Hair or fur is too thin to be printed strand by strand. It was joined to locks with {} of material.",
            volume(between)
        ),
        Note::LegsFitted { longer, shorter } => {
            let [longer, shorter] = [(longer, "longer"), (shorter, "shorter")]
                .map(|(by, how)| (by > 0.0).then(|| format!("up to {} {how}", mm(by))));
            let told: Vec<_> = [longer, shorter].into_iter().flatten().collect();
            format!("So that all feet stand, legs were made {}.", told.join(" and "))
        }
        Note::RaisedFoot { at, above } => format!(
            "A part ends {} above the {}, such as a raised paw or a tail, at {}.",
            mm(above),
            ground(standing),
            place(stand.place(at))
        ),
        Note::TookOff { index, length } => {
            format!("Repair {} took off a part {} long.", index + 1, mm(length * stand.height_mm))
        }
        Note::RepairWithoutEffect { index } => {
            let why = repairs.get(index).map(|repair| no_effect(repair, stand)).unwrap_or_default();
            format!("Repair {} has no effect any more: {why}.", index + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use miniaturist_figure::{Spot, StandingFoot};
    use miniaturist_geometry::{
        glam::{Affine3A, Vec2},
        picture::Camera,
    };

    use super::*;

    /// A figure without base, name and feet.
    fn nothing() -> Standing {
        Standing { feet: Vec::new(), is_flat: true, tipped_degrees: 0.0, base: None, name: None }
    }

    #[test]
    fn what_spoils_the_stand_is_told_in_words() {
        let told = |kind| problem(&kind, &nothing());
        for (kind, sentence) in [
            (FindingKind::FootHangs { feet: 1, gap: 9.52 }, "1 foot hangs 9.5 mm above the ground"),
            (
                FindingKind::FootHangs { feet: 2, gap: 9.52 },
                "2 feet hang in the air, up to 9.5 mm above the ground",
            ),
            (
                FindingKind::BesideBase { feet: 0, over: 8.0 },
                "the figure reaches 8 mm over the edge of the base",
            ),
            (FindingKind::BesideBase { feet: 1, over: 8.0 }, "1 foot reaches 8 mm over the edge of the base"),
            (FindingKind::BesideBase { feet: 3, over: 8.0 }, "3 feet reach 8 mm over the edge of the base"),
            (
                FindingKind::NameOverEdge { over: 4.2 },
                "the name reaches 4.2 mm over the edge, and that part is cut off",
            ),
            (FindingKind::NameCovered, "the figure stands on the name"),
        ] {
            assert_eq!(told(kind), sentence);
        }
    }

    #[test]
    fn a_repair_of_a_thin_part_says_that_it_adds_nothing_elsewhere() {
        let stand = crate::tests::upright(70.0, 0.0, Vec3::ZERO);
        let at = Spot { x: 0.1, y: 0.0, z: 0.5 };
        let thin = Repair::Thicken { at, radius: 0.1, by_mm: 0.6, below_mm: Some(1.2) };
        assert_eq!(
            repair(&thin, &stand, true),
            "made it up to 0.6 mm thicker than the raw model on each side around [7, 0, 35] with a reach of 7 mm, but \
             only where it was thinner than 1.2 mm"
        );
        assert!(repair(&thin, &stand, false).starts_with("make it up to 0.6 mm thicker"));
        assert!(repair(&thin, &stand, false).ends_with("but only where it is thinner than 1.2 mm"));
    }

    #[test]
    fn notes_say_exactly_what_happened() {
        let stand = crate::tests::upright(70.0, 90.0, Vec3::Z * 3.0);
        let at = Spot { x: 0.1, y: -0.2, z: 0.5 };
        let repairs = [Repair::CutFlat { height: 0.1, up: None }, Repair::CloseHole { at, radius: 0.1 }];
        for (told, sentence) in [
            (
                Note::LooseParts { count: 1, at, length: 0.1 },
                "A loose part of the raw model was left out, 7 mm long, near [14, 7, 38]. Only another model can bring \
                 it back.",
            ),
            (
                Note::LooseParts { count: 3, at, length: 0.2 },
                "3 loose parts of the raw model were left out, the longest one 14 mm long, near [14, 7, 38]. Only \
                 another model can bring them back.",
            ),
            (Note::Levelled { degrees: 4.26 }, "The figure was tipped by 4.3° so that it stands flat."),
            (
                Note::NotLevelled { degrees: 40.0 },
                "To stand flat, the figure would have to be tipped by 40°, so it was left as it is. It may lie on its \
                 side or stand on its head.",
            ),
            (
                Note::MadeUp { share: 0.3, at },
                "At least 30 % of the surface was missing in the raw model and is made up, the largest part near [14, 7, 38].",
            ),
            (Note::FilledCavities { volume: 84.94 }, "Hidden spaces of 84.9 mm³ were filled."),
            (
                Note::JoinedStrands { volume: 2500.0 },
                "Hair or fur is too thin to be printed strand by strand. It was joined to locks with 2.5 cm³ of \
                 material.",
            ),
            (
                Note::RaisedFoot { at, above: 2.24 },
                "A part ends 2.2 mm above the ground, such as a raised paw or a tail, at [14, 7, 38].",
            ),
            (
                Note::LegsFitted { longer: 4.36, shorter: 3.7 },
                "So that all feet stand, legs were made up to 4.4 mm longer and up to 3.7 mm shorter.",
            ),
            (
                Note::LegsFitted { longer: 0.0, shorter: 3.7 },
                "So that all feet stand, legs were made up to 3.7 mm shorter.",
            ),
            (Note::TookOff { index: 0, length: 0.2 }, "Repair 1 took off a part 14 mm long."),
            (
                Note::RepairWithoutEffect { index: 1 },
                "Repair 2 has no effect any more: there is no hole to close at [14, 7, 38].",
            ),
        ] {
            assert_eq!(note(&told, &repairs, &stand, &nothing()), sentence);
        }
        let foot =
            StandingFoot { at: Vec3::ZERO, gap: 0.0, state: FootState::Stands, over: 0.0, longer: 0.0 };
        let on_feet = Standing { feet: vec![foot], ..nothing() };
        let tipped = note(&Note::Levelled { degrees: 13.8 }, &repairs, &stand, &on_feet);
        assert_eq!(tipped, "The figure was tipped by 13.8° so that it stands on its feet.");
    }

    #[test]
    fn a_difference_never_reads_as_large_as_the_error() {
        let camera = Camera { from_world: Affine3A::IDENTITY, focal: 1.0, center: Vec2::ZERO };
        let told = |kind, size| {
            let place = Difference { kind, size, in_photo: Vec2::ZERO, on_figure: Vec3::Z, is_sure: true };
            let result =
                PhotoResult { verdict: Verdict::Differs, camera, differences: vec![place], error: 1.86 };
            differences("photo-1", &result).unwrap()
        };
        let error = "Up to 1.9 mm could be an error of the measurement.";
        assert_eq!(
            told(Kind::Missing, 1.94),
            format!("- photo-1: the figure lacks just over 1.9 mm at [0, 0, 1]. {error}")
        );
        assert_eq!(
            told(Kind::Extra, 2.5),
            format!("- photo-1: the figure has 2.5 mm more than the photo shows at [0, 0, 1]. {error}")
        );
    }

    #[test]
    fn several_hollow_spaces_are_told_in_one_sentence() {
        let kinds = [213.04, 84.9].map(|volume| FindingKind::HiddenCavity { volume });
        let one = "there is a hollow space of 84.9 mm³ inside, without an opening wider than 2 mm";
        assert_eq!(together(&[&kinds[1]], &nothing()), one);
        let both = "there are 2 hollow spaces inside, the largest of 213 mm³";
        assert_eq!(together(&kinds.each_ref(), &nothing()), both);
    }

    #[test]
    fn a_thin_leg_never_reads_as_thick_enough() {
        let leg =
            |diameter| problem(&FindingKind::ThinLeg { diameter, wanted: 2.5, height: 7.0 }, &nothing());
        assert_eq!(leg(2.44), "a leg is 2.4 mm thick at 7 mm above the base and should have 2.5 mm");
        assert_eq!(
            leg(2.46),
            "a leg is just under 2.5 mm thick at 7 mm above the base and should have 2.5 mm"
        );
        let part = |length| FindingKind::ThinPart { length, volume: 3000.0, wanted: 1.2 };
        assert_eq!(
            problem(&part(5.24), &nothing()),
            "a part of 5.2 mm length and 3 cm³ is thinner than 1.2 mm"
        );
        assert_eq!(together(&[&part(5.0), &part(4.0)], &nothing()), "2 parts are thinner than 1.2 mm");
    }
}
