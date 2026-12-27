//! The colours of a figure, its base and its name.

use std::{
    collections::BTreeSet,
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use miniaturist_colours::{
    Colour, Colours, Fine, Full, MOST_FILAMENTS, Marked, Markings, Place, Print, Source, Spotted, brighter,
    carry,
};
use miniaturist_figure::{Figure, Method, Piece, Stand};
use miniaturist_geometry::{Mesh, glam::Vec3};
use tracing::warn;

use crate::{
    Answer, Caller, Engine, Picture,
    base::followed,
    cache::{Counted, Slot},
    changes::needed,
    desk::changed,
    finished::{Finished, no_model},
    operations::{FigureColours, SetColours},
    pictures::{Side, View},
    project::{Project, State},
    refused::Refused,
    repairs::on_figure,
    words,
    work::Work,
};

/// Says that the app chooses the colour of the base or the name.
const AUTOMATIC: &str = "automatic";

impl Engine {
    pub(crate) fn set_colours(
        &self,
        input: &SetColours,
        by: &Caller,
        work: &Work,
    ) -> Result<Answer, Refused> {
        let done = self.choose_colours(input, by, work)?;
        self.outcome(&input.project, work, &done, Finished::coloured)
    }

    /// Makes the colours from the photo, if they are wanted and not there yet, and then changes what `input` says. Tells how.
    pub(crate) fn choose_colours(
        &self,
        input: &SetColours,
        by: &Caller,
        work: &Work,
    ) -> Result<String, Refused> {
        let id = &input.project;
        let seen = self.load(id)?;
        work.belongs_to(id);
        let source = match input.figure {
            Some(FigureColours::One | FigureColours::Model) if input.other_try => {
                return Err(
                    "other_try makes new colours from the photo. Leave out figure, or take \"photo\".".into(),
                );
            }
            Some(FigureColours::One) => Some(Source::One),
            Some(FigureColours::Model) => Some(Source::Model),
            Some(FigureColours::Photo) => Some(Source::Photo(0)),
            None => input.other_try.then_some(Source::Photo(0)),
        };
        if input.at.is_some() || input.size_mm.is_some() || input.colour.is_some() {
            return self.colour_place(&PlaceByHand::read(input, seen.state())?, id, by, work);
        }
        // Nobody should wait for minutes to hear that something else is wrong.
        let owned = self.filaments().unwrap_or_default();
        let suggested = self.known(id, &seen).filter(|_| seen.state().is_split());
        let suggested = suggested.map(|it| it.filaments.of_figure().iter().copied().flatten().collect());
        let suggested: Vec<Colour> = suggested.unwrap_or_default();
        let method = input.full.map(|full| method_for(full, input.figure, &seen));
        let wish = Wish { input, source, method, owned: &owned, suggested: &suggested, earlier: None };
        edit(&mut seen.state().clone(), &wish)?;
        let source = match source {
            Some(Source::Photo(_)) => {
                work.beside(true);
                let attempt = self.make_colours(id, &seen, input.other_try, by, work)?;
                work.beside(false);
                Some(Source::Photo(attempt))
            }
            other => other,
        };
        self.change(id, by, work, |project, state| {
            if source == Some(Source::Model) && self.model(id, project)?.colors.is_empty() {
                return Err("The 3D model has no colours. Name one filament for the figure.".into());
            }
            if matches!(source, Some(Source::Photo(_))) && state.model != seen.state().model {
                return Err(changed());
            }
            let earlier = source.and_then(|source| project.earlier_colours(source));
            let method = input.full.map(|full| method_for(full, input.figure, project));
            edit(state, &Wish { source, method, earlier, ..wish })
        })
    }

    /// Gives a place on the figure another colour, and takes back what somebody did at the same place before.
    fn colour_place(
        &self,
        place: &PlaceByHand,
        id: &str,
        by: &Caller,
        work: &Work,
    ) -> Result<String, Refused> {
        let desk = self.desk(id);
        // Until the change is saved, so that the next click sees it.
        let _my_turn = self.turn(&desk, work)?;
        let before = self.finished(id, &desk, work)?;
        let (project, figure, slot) = (&before.project, &before.figure, &before.known.slot);
        let (stand, source) = (&figure.stand, project.state().colours.figure);
        let given = on_figure(place.at, &before)?;
        let part = match figure.finished.nearest_triangle(given).map(|triangle| figure.pieces[triangle]) {
            Some(Piece::Base) => Some("base"),
            Some(Piece::Name) => Some("name"),
            _ => None,
        };
        if let Some(part) = part {
            let at = words::place(given);
            return Err(format!("{at} is on the {part}, which has one colour. Choose it with {part}.").into());
        }
        // A place that somebody has read off a picture is often a little beside the surface.
        let at = figure.nearest(given);
        if let Some(beside) = words::beside(given, figure).filter(|_| at.distance(given) > BESIDE) {
            return Err(beside.into());
        }
        // Only whole markings need to know where they are.
        let marking: Box<dyn Fn(Vec3) -> Option<usize>> = match place.size_mm {
            Some(_) => Box::new(|_| None),
            None => {
                let marked = self.marked(id, project, figure, slot)?;
                Box::new(move |at| marked.of(marked.fine().nearest(at)?))
            }
        };
        let new = Spotted { at, size_mm: place.size_mm };
        self.change(id, by, work, |project, state| {
            if !self.slot(id, project).has_same_figure(slot) || state.colours.figure != source {
                return Err(changed());
            }
            let then = state.clone();
            state.colours.places.retain(|old| !takes_place_of(new, spotted(old, stand), &marking));
            let size = place.size_mm.map(|size| size / stand.height_mm);
            state.colours.places.push(Place { at: stand.spot(at), size, colour: place.colour });
            check_limit(&then, state)?;
            let what = match place.size_mm {
                Some(size) => format!("a dot of {}", words::mm(size)),
                None => "the area".into(),
            };
            Ok(format!("coloured {what} at {} in {}", words::place(at), words::colour(place.colour)))
        })
    }
}

/// The limits of the brightness.
const DARKEST: f32 = 0.7;
const BRIGHTEST: f32 = 3.0;

const ONLY_FULL: &str = "Only a figure in all colours of its photo or 3D model can be made brighter: figure=\"photo\" and \
                         full=true. Filaments have the colour they have.";

/// Changes the brightness and says how.
fn set_brightness(state: &mut State, brightness: f32) -> String {
    let brightness = (100.0 * brightness).round() / 100.0;
    state.colours.brightness = Some(brightness).filter(|&it| it != 1.0);
    format!("set the brightness to {brightness}")
}

/// Farther beside the surface than this, in mm, nobody can tell which place is meant.
const BESIDE: f32 = 3.0;

/// A place that somebody wants in another colour.
struct PlaceByHand {
    at: Vec3,
    /// None for the whole marking there.
    size_mm: Option<f32>,
    colour: Colour,
}

impl PlaceByHand {
    fn read(input: &SetColours, state: &State) -> Result<Self, Refused> {
        let SetColours { at, size_mm, colour, .. } = input;
        let (Some(at), Some(colour)) = (at, colour) else {
            return Err("To correct a place, say where with at, and which colour it gets with colour.".into());
        };
        let is_alone = SetColours {
            project: input.project.clone(),
            at: Some(*at),
            size_mm: *size_mm,
            colour: Some(colour.clone()),
            ..SetColours::default()
        };
        if *input != is_alone {
            return Err("Correct a place in a call of its own, without other choices of colours.".into());
        }
        if state.colours.figure == Source::One {
            return Err("The figure has one colour, so there is nothing to correct. Give it those of its photo or 3D model \
                        first: figure=\"photo\" or \"model\"."
                .into());
        }
        if state.is_full() && size_mm.is_none() {
            return Err("In all colours, a figure has no areas of a single one. Name size_mm for a round dot, such as 1.5 \
                        for an eye."
                .into());
        }
        let size_mm = size_mm.map(|size| needed("size_mm", Some(size), 1.0, 30.0)).transpose()?;
        Ok(Self { at: (*at).into(), size_mm, colour: read(colour)? })
    }
}

/// Whether nothing is left to see of an older place once a new one has its colour.
fn takes_place_of(new: Spotted, old: Spotted, marking: &dyn Fn(Vec3) -> Option<usize>) -> bool {
    /// So near, in mm, they are the same spot: somebody tries another size there, or only the spot instead of all around it.
    const SAME: f32 = 0.05;
    let far = new.at.distance(old.at);
    if far < SAME {
        return true;
    }
    match (new.size_mm, old.size_mm) {
        (Some(size), Some(old_size)) => far + old_size / 2.0 <= size / 2.0,
        (None, None) => marking(new.at) == marking(old.at),
        // A dot lies on top of an area.
        _ => false,
    }
}

/// Where a place is on a figure that stands like this, in mm.
fn spotted(place: &Place, stand: &Stand) -> Spotted {
    Spotted { at: stand.place(place.at), size_mm: place.size.map(|size| size * stand.height_mm) }
}

/// Refuses one colour too many.
fn check_limit(before: &State, after: &State) -> Result<(), Refused> {
    let count = |state: &State| {
        let chosen = state.colours.filaments.iter().flatten().copied();
        chosen.chain(state.other_colours()).collect::<BTreeSet<_>>().len()
    };
    // A base that is back again can have made it too many before. Whoever takes one out then is on the right way.
    if !after.is_full() && count(after) > MOST_FILAMENTS && count(after) >= count(before) {
        return Err(format!(
            "At most {MOST_FILAMENTS} colours on one figure, base and name included. Take one out first."
        )
        .into());
    }
    Ok(())
}

/// How a figure looks.
pub(crate) enum Coat {
    /// Nobody has chosen a colour.
    Clay,
    Filaments(Arc<Print>),
    /// All colours of the raw model or its photo.
    Full(Box<Full>),
}

impl Coat {
    /// The whole figure in its colours.
    pub fn view<'a>(&'a self, figure: &'a Figure) -> Result<View<'a>, Refused> {
        match self {
            Self::Clay => View::of(&figure.finished),
            Self::Filaments(print) => {
                Ok(View { paint: print.paint(), ..View::of(print.mesh(&figure.finished))? })
            }
            Self::Full(full) => Ok(View { paint: full.paint(), ..View::of(full.mesh())? }),
        }
    }
}

impl Finished {
    /// The whole figure in its colours, or in clay as long as nobody has chosen one.
    pub fn view(&self) -> Result<View<'_>, Refused> {
        self.coat.view(&self.figure)
    }

    /// The picture for an answer about colours. None if there is no figure.
    pub fn coloured(finished: Option<&Self>) -> Result<Vec<Picture>, Refused> {
        let Some(finished) = finished else { return Ok(Vec::new()) };
        let picture = finished.view()?.from(&Side::four());
        // Always the same file, or every tap on a colour would leave one behind.
        Ok(vec![finished.known.slot.picture("coloured", "figure in its colours", picture)?])
    }
}

impl Engine {
    /// The colours of a figure.
    pub(crate) fn coat(
        &self,
        id: &str,
        project: &Project,
        figure: &Figure,
        slot: &Slot,
    ) -> Result<Coat, Refused> {
        let state = project.state();
        if state.is_plain() {
            return Ok(Coat::Clay);
        }
        if !state.is_full() {
            return self.print(id, project, figure, slot).map(Coat::Filaments);
        }
        let fine = self.fine(&slot.folder, figure)?;
        let carried = self.carried(id, project, figure, slot)?;
        let brighter = state.colours.brightness.map(|times| brighter(&carried, times));
        let own = brighter.as_ref().unwrap_or(&carried);
        let places = state.colours.places.iter();
        let dots: Vec<_> = places.map(|place| (spotted(place, &figure.stand), place.colour)).collect();
        Ok(Coat::Full(Box::new(Full::new(fine, own, state.colours.beside_full(), &dots))))
    }

    /// The colours that a finished figure gets from its raw model or a photo, one for each point of its fine surface.
    fn carried(
        &self,
        id: &str,
        project: &Project,
        figure: &Figure,
        slot: &Slot,
    ) -> Result<Arc<Vec<[u8; 3]>>, Refused> {
        let fine = self.fine(&slot.folder, figure)?;
        self.carried.get(&of_source(&slot.folder, project.state()), || {
            let raw = self.model(id, project)?;
            let own = carry(&fine, &raw, &self.raw_colours(id, project, &raw)?, &figure.stand);
            Ok(match &*self.tone(id, project, slot, &|| false)? {
                Some(tone) => tone.on(&own),
                None => own,
            })
        })
    }

    /// The surface of a figure in triangles that are small enough for all its colours. `folder` is the one of the figure.
    pub(crate) fn fine(&self, folder: &Path, figure: &Figure) -> Result<Arc<Fine>, Refused> {
        let make = || Ok(Fine::new(&figure.finished, &figure.pieces, figure.stand.height_mm));
        self.fines.get(folder, make)
    }

    /// The colours that the figure gets from its raw model or a photo, one for each point of the raw model.
    fn raw_colours(&self, id: &str, project: &Project, raw: &Mesh) -> Result<Vec<[u8; 3]>, Refused> {
        match project.state().colours.figure {
            Source::Photo(attempt) => self.read_colours(id, project, attempt, raw.positions.len()),
            Source::One | Source::Model => Ok(raw.colors.clone()),
        }
    }

    /// The figure with the markings in its colours.
    pub(crate) fn marked(
        &self,
        id: &str,
        project: &Project,
        figure: &Figure,
        slot: &Slot,
    ) -> Result<Arc<Marked>, Refused> {
        let state = project.state();
        self.marked.get(&of_source(&slot.folder, state), || {
            let model = project.model().ok_or_else(|| no_model(id))?;
            let of_model = of_source(&self.model_file(id, model), state);
            // Like the tone, they belong to the print method.
            let method = state.recipe.method;
            let name = of_model.join(format!("{}-{method:?}", Markings::size(&figure.stand)));
            let markings = self.markings.get(&name, || {
                let raw = self.raw_model(id, model)?;
                let markings = Markings::new(&raw, &self.raw_colours(id, project, &raw)?, &figure.stand);
                Ok(match &*self.tone(id, project, slot, &|| false)? {
                    Some(tone) => markings.in_tone(tone),
                    None => markings,
                })
            })?;
            Ok(Marked::new(self.fine(&slot.folder, figure)?, markings, &figure.stand))
        })
    }

    /// The filament of each triangle of a figure.
    fn print(
        &self,
        id: &str,
        project: &Project,
        figure: &Figure,
        slot: &Slot,
    ) -> Result<Arc<Print>, Refused> {
        let state = project.state();
        let method = state.recipe.method;
        let print = self.prints.get(&slot.colours, || {
            if !state.is_split() {
                return Ok(Print::new(&figure.finished, &figure.pieces, &state.filaments(&[]), method));
            }
            let marked = self.marked(id, project, figure, slot)?;
            let suggested = match state.colours.filaments {
                Some(_) => Vec::new(),
                None => marked.suggest(&state.colours.to_choose_from(), &state.other_colours()),
            };
            let places = state.colours.places.iter();
            let places: Vec<_> = places.map(|place| spotted(place, &figure.stand)).collect();
            Ok(Print::split(&marked, &state.filaments(&suggested), &places, method))
        })?;
        if slot.counted().is_none() {
            let counted = Counted { filaments: print.filaments.clone(), spread: print.spread.clone() };
            match slot.keep_counted(&counted) {
                Ok(()) => self.news.tell_change(),
                Err(e) => warn!(%e, "the colours could not be kept in the cache"),
            }
        }
        Ok(print)
    }
}

/// A name for something that depends on where the colours of the figure come from, but not on filaments, base or name.
fn of_source(folder: &Path, state: &State) -> PathBuf {
    folder.join(format!("{:?}", state.colours.figure))
}

/// What a person has said, and what they had when they did.
#[derive(Clone, Copy)]
struct Wish<'a> {
    input: &'a SetColours,
    /// Where the colours of the figure come from, if that changes.
    source: Option<Source>,
    /// How it is printed, if somebody has said whether in full colour.
    method: Option<Method>,
    /// The filaments that the person has.
    owned: &'a [Colour],
    /// Those that the app has chosen for the figure so far, if it has several.
    suggested: &'a [Colour],
    /// The colours when they came from that source the last time.
    earlier: Option<&'a Colours>,
}

/// The print method for a figure in full colour, or the one that it had before: the last filament printer, and for a figure in
/// one colour the last method without full colour.
fn method_for(full: bool, figure: Option<FigureColours>, project: &Project) -> Method {
    if full {
        return Method::PrintService;
    }
    let is_one = match figure {
        Some(figure) => figure == FigureColours::One,
        None => project.state().colours.figure == Source::One,
    };
    let mut before = project.history[..=project.position].iter().rev().map(|change| &change.state);
    let last =
        before.find(|it| if is_one { !it.is_full() } else { it.recipe.method != Method::PrintService });
    last.map(|it| it.recipe.method).unwrap_or_default()
}

/// Changes the colours and says how.
fn edit(state: &mut State, wish: &Wish) -> Result<String, Refused> {
    let Wish { input, source, method, owned, suggested, earlier } = *wish;
    let mut what: Vec<String> = Vec::new();
    let before = state.clone();
    // This comes first, because it says how many colours there is room for.
    state.recipe.method = method.unwrap_or(state.recipe.method);
    if let Some(source) = source {
        let told = match source {
            Source::One => "gave the figure one colour",
            Source::Model => "gave the figure the colours of its 3D model",
            Source::Photo(_) if input.other_try => "gave the figure other colours from the photo",
            Source::Photo(_) => "gave the figure the colours from the photo",
        };
        what.push(told.into());
        let is_other = state.colours.figure != source;
        state.colours.take_from(source);
        if let Some(earlier) = earlier.filter(|_| is_other) {
            what.extend(bring_back(state, earlier));
        }
    }
    if let Some(method) = method {
        if input.full == Some(true) && state.colours.figure == Source::One {
            return Err("Full colour needs the colours of the photo or the 3D model. Take figure=\"photo\" or \"model\" \
                        with it."
                .into());
        }
        what.push(format!("set the print method to {}", words::method(method)));
        let base = state.recipe.base.clone();
        state.recipe.follow()?;
        what.extend(followed(&base, &state.recipe.base));
    }
    if let Some(names) = &input.filaments {
        what.push(choose_filaments(state, names, suggested)?);
    }
    let is_left_to_app = state.colours.figure != Source::One && state.colours.filaments.is_none();
    if is_left_to_app && (source.is_some() || input.filaments.is_some()) {
        state.colours.owned = owned.into();
    }
    let [has_base, has_name] = state.has_base_and_name();
    if let Some(name) = &input.base {
        let colour = read_or_automatic(name)?;
        if colour.is_some() && !has_base {
            return Err(
                "There is no base to give a colour. Add one with set_base first, or leave out base.".into()
            );
        }
        what.push(in_words("base", colour));
        state.colours.base = colour;
    }
    if let Some(name) = &input.name {
        let colour = read_or_automatic(name)?;
        if colour.is_some() && !has_name {
            return Err("There is no name on the base to give a colour. Write one with set_base first, or leave out name."
                .into());
        }
        what.push(in_words("name", colour));
        state.colours.name = colour;
    }
    if let Some(brightness) = input.brightness {
        let brightness = needed("brightness", Some(brightness), DARKEST, BRIGHTEST)?;
        if !state.is_full() {
            return Err(ONLY_FULL.into());
        }
        what.push(set_brightness(state, brightness));
    }
    if what.is_empty() {
        return Err(
            "Name what to change: figure, full, filaments, base, name or brightness. Or correct a place with at and colour."
                .into(),
        );
    }
    // Whoever goes back to filaments has chosen no colour just now. If the print has no room for one, the app says so.
    if source.is_some() || input.filaments.is_some() || input.base.is_some() || input.name.is_some() {
        check_limit(&before, state)?;
    }
    Ok(what.join(", "))
}

/// Whoever has a look at the figure in one colour and comes back finds what they had chosen. Base and name stay as they are, so
/// that can be too much for one print: then the choice begins anew. Tells what is back.
fn bring_back(state: &mut State, earlier: &Colours) -> Option<String> {
    let Colours { base, name, .. } = state.colours;
    let before = mem::replace(&mut state.colours, Colours { base, name, ..earlier.clone() });
    if state.colours == before || check_limit(&State::default(), state).is_err() {
        state.colours = before;
        return None;
    }
    Some("brought back what was chosen for them before".into())
}

/// Changes the filaments of the figure itself. No name leaves them to the app, or to the person at the printer.
/// Whoever takes one out means the places by hand in its colour, too. Those in a colour that the figure itself didn't have stay.
fn choose_filaments(state: &mut State, names: &[String], suggested: &[Colour]) -> Result<String, Refused> {
    let is_one = state.colours.figure == Source::One;
    if state.is_full() {
        return Err(
            "A print service prints all colours of the figure, so it needs no filaments. Take full=false \
                    for a few of them, or figure=\"one\" for a single one."
                .into(),
        );
    }
    let mut filaments = Vec::new();
    for name in names {
        let colour = read(name)?;
        if !filaments.contains(&colour) {
            filaments.push(colour);
        }
    }
    if is_one && filaments.len() > 1 {
        return Err("The figure has one colour. Name one filament for it, or take several together with figure=\"photo\" or \
                    \"model\"."
            .into());
    }
    let mut told = match filaments.len() {
        0 if is_one => "left the colour of the figure open".into(),
        0 => "left the filaments of the figure to the app".into(),
        _ => format!("chose {} for the figure", words::colours_in_words(&filaments)),
    };
    if !filaments.is_empty() {
        let before = state.colours.filaments.as_deref().unwrap_or(suggested);
        let is_out = |colour: &Colour| before.contains(colour) && !filaments.contains(colour);
        let count = state.colours.places.len();
        state.colours.places.retain(|place| !is_out(&place.colour));
        if state.colours.places.len() < count {
            told += ", and took back what was coloured by hand in one that is out";
        }
    }
    state.colours.filaments = (!filaments.is_empty()).then_some(filaments);
    if state.colours.filaments.is_some() {
        state.colours.owned.clear();
    }
    Ok(told)
}

fn in_words(part: &str, colour: Option<Colour>) -> String {
    match colour {
        None => format!("made the colour of the {part} automatic"),
        Some(colour) => format!("chose {} for the {part}", words::colour(colour)),
    }
}

fn read_or_automatic(text: &str) -> Result<Option<Colour>, Refused> {
    if text.trim().eq_ignore_ascii_case(AUTOMATIC) { Ok(None) } else { read(text).map(Some) }
}

fn read(text: &str) -> Result<Colour, Refused> {
    text.parse().map_err(|unknown| format!("{unknown}.").into())
}
