use std::sync::Arc;

use miniaturist_geometry::{
    Bounds, Grid, Mesh,
    glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles},
};
use rayon::prelude::*;

use crate::{
    Base, BaseShape, FittedLeg, Font, FootState, Limits, Placement, PrintReport, Recipe, Repair, Spot, Stand,
    Standing, StandingFoot,
    base::{Layout, fitting, layout},
    body::{Body, close},
    cells::minus,
    check::{Cure, Finding, FindingKind, Part, check, how_it_stands},
    feet::{Foot, Footing, LOW, Skin},
    join::{Piece, join, lighten},
    place::{Placed, left_out, place},
    polish::polish,
    repair,
    strands::join_strands,
    strengthen::{Strengths, thin_places},
    surface::surface,
    values,
};

/// Makes figures from one raw model. It remembers the results of its steps, so that a change of the base doesn't
/// close the body again.
pub struct Maker {
    model: Arc<Mesh>,
    solid: Solid,
    /// The surface of the body after all repairs except for those that thicken it.
    surface: Latest<Repaired>,
    /// The same after all repairs, if some thicken it.
    thickened: Latest<Repaired>,
    /// What tells where the feet of that surface are.
    skin: Latest<Option<Skin>>,
    /// How the figure stands if the app sets it on its feet. Whoever tips it further tips the same ones.
    by_itself: Latest<Footing>,
    /// The figure at its final size on its feet, not turned yet.
    figure: Latest<OnFeet>,
    /// The same for [`Maker::what_if`], but with all its triangles.
    trial: Latest<OnFeet>,
    /// The figure at its final size before anything was thickened, neither tipped nor turned.
    subject: Latest<Mesh>,
}

/// The surface of a body after some repairs.
struct Repaired {
    mesh: Mesh,
    /// What the repairs found.
    notes: Vec<Note>,
    /// How strongly each of them worked at a place.
    strengths: Strengths,
}

/// A figure on its feet, not turned yet. All lengths in mm.
struct OnFeet {
    mesh: Mesh,
    /// What came off on the way.
    came_off: Option<Note>,
    tip: Quat,
    legs: Vec<FittedLeg>,
    feet: Vec<Foot>,
    /// Something wide touches its floor.
    is_wide: bool,
    /// Its middle lies above what touches its floor.
    is_steady: bool,
    /// It neither rests on its feet nor does the app know how to set it on them.
    is_lost: bool,
}

/// A figure that has its place on a base, before both are joined.
struct Placing {
    /// The figure, turned but not moved up onto the base yet.
    figure: Mesh,
    came_off: Option<Note>,
    /// The app has tipped the figure, so that it stands on its feet.
    was_tipped: bool,
    is_lost: bool,
    /// Box around the figure before it was turned.
    room: Bounds,
    layout: Layout,
    stand: Stand,
    standing: Standing,
    /// What is wrong with the way it stands.
    findings: Vec<Finding>,
}

/// What a change of the stand, the base or the name would lead to, see [`Maker::what_if`].
#[derive(Clone, Debug)]
pub struct Trial {
    /// How the figure would stand.
    pub stand: Stand,
    /// Feet, base and name.
    pub standing: Standing,
    /// What would be wrong with them. The rest of the print check isn't among it.
    pub findings: Vec<FindingKind>,
}

/// The steps from the raw model to a solid body.
struct Solid {
    placed: Latest<Placed>,
    /// Which direction of the placed model has to point up so that it stands on its feet, and how high it is then.
    upright: Latest<Upright>,
    body: Latest<Body>,
    /// The same with its shaggy coat joined to locks, if it has one.
    with_locks: Latest<Option<Body>>,
}

struct Upright {
    /// The direction that points up as the recipe wants it.
    up: Vec3,
    /// The one that the app would choose.
    by_itself: Vec3,
    height: f32,
}

/// A leg gets longer if its foot doesn't reach at least this far into its base, in mm.
const LEAST_HOLD: f32 = 0.1;
/// A foot that ends less than this above the base touches it, in mm.
const NOTHING: f32 = 0.05;

/// The latest result of a step, with the part of the recipe that it depends on.
struct Latest<T>(Option<(Recipe, T)>);

/// A finished figure with everything known about it.
#[derive(Clone, Debug)]
pub struct Figure {
    /// The file to print: one closed body with base and name, in mm, floor at z = 0.
    pub finished: Mesh,
    /// What each triangle of `finished` belongs to.
    pub pieces: Vec<Piece>,
    /// What a photo should show: the figure without base and name, before anything was thickened for the print. It isn't
    /// tipped, turned or moved, and its legs are as they came, see [`Stand::on_finished`].
    pub subject: Mesh,
    /// Height of the base's upper side in mm; 0 without a base.
    pub base_top: f32,
    /// The raw model has colours.
    pub is_coloured: bool,
    /// How the figure stands on its base.
    pub stand: Stand,
    /// Its feet, its base and the name on it in numbers.
    pub standing: Standing,
    /// What happened on the way that a person should know.
    pub notes: Vec<Note>,
    /// Can it be printed?
    pub report: PrintReport,
}

impl Figure {
    /// The place on the figure's surface that is nearest to a place, without base and name. Both are in mm on the finished
    /// figure.
    pub fn nearest(&self, place: Vec3) -> Vec3 {
        let nearest = self.subject.nearest(self.stand.on_subject(place));
        nearest.map_or(place, |nearest| self.stand.on_finished(nearest))
    }

    /// How much material the repairs of its recipe have added at a spot on the surface, in mm. The recipe says that, except
    /// where a repair has only thickened what was too thin. There it is measured, which includes what every foot gets close
    /// to a base.
    pub fn added_at(&self, recipe: &Recipe, spot: Spot) -> f32 {
        let (told, most) = (recipe.added_at(spot), recipe.most_added_to_thin(spot));
        if most <= told {
            return told;
        }
        let outside = self.finished.nearest(self.stand.place(spot));
        told.max(outside.map_or(0.0, |place| place.distance(self.nearest(place))).min(most))
    }
}

/// Something that happened while making the figure.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "note", rename_all = "snake_case")]
pub enum Note {
    /// Parts of the raw model hung loose or by a thread and were left out. Crumbs don't count.
    LooseParts {
        /// Number of parts longer than a twentieth of the figure's height.
        count: usize,
        /// Middle of the longest one.
        at: Spot,
        /// Its length, as part of the figure's height.
        length: f32,
    },
    /// The figure was tipped onto its feet.
    Levelled {
        /// Angle in degrees.
        degrees: f32,
    },
    /// The figure would have to be tipped so far that it was left as it is.
    NotLevelled {
        /// Angle in degrees.
        degrees: f32,
    },
    /// Parts of the surface were missing in the raw model, for example the underside, and are made up.
    MadeUp {
        /// Share of the whole surface, from 0 to 1.
        share: f32,
        /// Middle of the largest of them.
        at: Spot,
    },
    /// Hollow legs or other hidden spaces were filled.
    FilledCavities {
        /// Volume in mm³.
        volume: f64,
    },
    /// The strands of a shaggy coat were joined to locks, because they are too thin to be printed one by one.
    JoinedStrands {
        /// Volume in mm³ that was filled between them.
        volume: f64,
    },
    /// Legs were made longer or shorter so that all feet stand.
    LegsFitted {
        /// The most that one of them got longer, in mm.
        longer: f32,
        /// The most that one of them got shorter, in mm.
        shorter: f32,
    },
    /// A part ends in the air above the base however the figure stands, such as a raised paw or a tail.
    RaisedFoot {
        /// Its lowest place.
        at: Spot,
        /// How far that is above the base, or above the ground without one, in mm.
        above: f32,
    },
    /// A repair has taken off a part.
    TookOff {
        /// Position of the repair in the recipe, counted from 0.
        index: usize,
        /// Longest side of the box around the part, as part of the figure's height.
        length: f32,
    },
    /// A repair found nothing to work on, for example because another model was chosen.
    RepairWithoutEffect {
        /// Position of the repair in the recipe, counted from 0.
        index: usize,
    },
}

/// Why no figure came out.
#[derive(Debug, thiserror::Error)]
pub enum FigureError {
    /// A value of the recipe doesn't work.
    #[error("{0}")]
    Recipe(String),
    /// A number of the recipe lies outside of its range, which includes both ends.
    #[error("{what} has to be between {from} and {to}{unit}, not {value}{unit}.")]
    OutOfRange {
        /// Its name in the recipe, for example "height_mm".
        name: &'static str,
        /// What it is, for a sentence.
        what: &'static str,
        /// The number itself.
        value: f32,
        /// The smallest one that works.
        from: f32,
        /// The largest one that works.
        to: f32,
        /// What stands behind the numbers in a sentence, for example " mm".
        unit: &'static str,
    },
    /// The typeface lacks a character of the name on the base.
    #[error("The typeface lacks \"{letter}\", {} has all the letters of this name.", or_none(*other))]
    LetterMissing {
        /// The character with its accents.
        letter: String,
        /// The first typeface that has all characters of the name.
        other: Option<Font>,
    },
    /// The figure would be longer than large home printers can print.
    #[error(
        "At a height of {height_mm} mm, the figure would be {length_mm:.0} mm long. Up to {} mm are possible, at a \
         height of {highest_mm} mm.",
        values::LONGEST
    )]
    TooLong {
        /// The height that was asked for.
        height_mm: f32,
        /// Its longest side at this height.
        length_mm: f32,
        /// The largest height that works.
        highest_mm: f32,
    },
    /// The name on the base can't be written so large that it can be printed.
    #[error(
        "There is no room for this name: even with the smallest letters that can be printed, its base would be too long. \
         Use a shorter name or another typeface."
    )]
    NoRoomForName,
    /// Somebody has put the base where it doesn't carry the figure.
    #[error("No foot stands on the base like that.")]
    OffBase,
    /// The raw model holds nothing that could become a figure.
    #[error("the model can't become a figure: {0}")]
    Model(String),
    /// The work was stopped from outside.
    #[error("stopped")]
    Stopped,
}

/// For the sentence about a letter that is missing.
fn or_none(other: Option<Font>) -> String {
    other.map_or("and no other one".into(), |font| format!("but {font:?}").to_lowercase())
}

/// The steps on the way to a figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Setting the model upright.
    Place,
    /// Closing it to a solid body.
    Close,
    /// Applying the repairs.
    Repair,
    /// Working out the surface.
    Surface,
    /// Adding base and name.
    Base,
    /// Checking whether it can be printed.
    Check,
}

impl Maker {
    /// Maker for a raw model in any size and position, Z up.
    pub fn new(model: Arc<Mesh>) -> Self {
        Self {
            model,
            solid: Solid {
                placed: Latest(None),
                upright: Latest(None),
                body: Latest(None),
                with_locks: Latest(None),
            },
            surface: Latest(None),
            thickened: Latest(None),
            skin: Latest(None),
            by_itself: Latest(None),
            figure: Latest(None),
            trial: Latest(None),
            subject: Latest(None),
        }
    }

    /// Makes the figure of a recipe. `begins` is called before each step, and stops the work if it returns false.
    pub fn make(&mut self, recipe: &Recipe, begins: &dyn Fn(Step) -> bool) -> Result<Figure, FigureError> {
        recipe.check()?;
        let begin = |step| if begins(step) { Ok(()) } else { Err(FigureError::Stopped) };
        let placing = self.place_on_base(recipe, false, &begin)?;
        let Placing {
            mut figure,
            came_off,
            was_tipped,
            is_lost,
            room,
            layout,
            stand,
            standing,
            mut findings,
        } = placing;
        let is_about_name = |it: &&mut Finding| it.suggestion == Some(Cure::Fit(Part::Name));
        if findings.iter_mut().any(|it| is_about_name(&it)) {
            let fit = fitting(&layout, &figure, &recipe.base, &recipe.method.limits());
            let about_name = findings.iter_mut().filter(is_about_name);
            about_name.for_each(|finding| finding.suggestion = Some(Cure::FitName(fit)));
        }
        figure.transform(Affine3A::from_translation(layout.shift));
        let (finished, pieces) = join(&figure, &layout.build())?;

        begin(Step::Check)?;
        let everywhere = Strengths::default();
        let strengths = self.after_repairs(recipe).map_or(&everywhere, |repaired| &repaired.strengths);
        let report = check(&finished, layout.top, &stand, room, recipe, strengths, findings)?;
        let notes = self.notes(recipe, &stand, &standing, came_off, was_tipped, is_lost);
        let subject = self.subject.known().cloned().unwrap_or_default();
        Ok(Figure {
            finished,
            pieces,
            subject,
            base_top: layout.top,
            is_coloured: !self.model.colors.is_empty(),
            stand,
            standing,
            notes,
            report,
        })
    }

    /// What a recipe would lead to that differs from the one of the figure `now` only in turn, tips and base. `None` if more
    /// would change. It takes a small part of the time, because it neither joins the figure with its base nor checks its
    /// thickness. Only if this maker hasn't made that figure, it needs seconds.
    pub fn what_if(&mut self, now: &Recipe, recipe: &Recipe) -> Option<Result<Trial, FigureError>> {
        if of_body(now) != of_body(recipe) {
            return None;
        }
        let trial = recipe.check().and_then(|()| self.place_on_base(recipe, true, &|_| Ok(())));
        Some(trial.map(|Placing { stand, standing, findings, .. }| Trial {
            stand,
            standing,
            findings: findings.into_iter().map(|finding| finding.kind).collect(),
        }))
    }

    /// Everything up to the moment before figure and base are joined. A trial keeps the triangles that no print shows, because
    /// taking them out takes far longer than all the rest. That moves nothing by more than a few hundredths of a mm.
    fn place_on_base(
        &mut self,
        recipe: &Recipe,
        is_trial: bool,
        begin: &dyn Fn(Step) -> Result<(), FigureError>,
    ) -> Result<Placing, FigureError> {
        let (limits, base) = (recipe.method.limits(), &recipe.base);
        let Made { placed, up, by_itself, height, body, made_from } =
            self.solid.get(&self.model, recipe, begin)?;
        let repaired = |repairs: &[Repair], shown| surface_after(repairs, shown, placed, body, height, begin);
        let mut in_photo = Recipe { repairs: recipe.in_photo().repairs, ..made_from };
        let of_subject = self.surface.get(&in_photo, || repaired(&in_photo.repairs, Shown::InPhoto))?;
        in_photo.height_mm = height;
        let in_print = Recipe { repairs: recipe.repairs.clone(), ..in_photo.clone() };
        let Repaired { mesh: surface, .. } = match recipe.repairs.iter().any(Repair::is_for_print) {
            true => self.thickened.get(&in_print, || repaired(&recipe.repairs, Shown::Printed))?,
            false => of_subject,
        };

        begin(Step::Base)?;
        let sink = if base.shape == BaseShape::None { 0.0 } else { base.sink_mm };
        // What isn't deeper in the base than this gets longer legs. A deeper base never changes legs.
        let spare = if sink > 0.0 { sink.min(1.0) - 0.3 } else { 0.3 };
        let tolerance = (0.01 * recipe.height_mm).min(spare).max(LEAST_HOLD) / height;
        // A foot is held as soon as it reaches into the base.
        let holds = if sink > 0.0 { sink + NOTHING } else { 0.3 } / height;
        let sized = Recipe {
            method: recipe.method,
            base: Base { sink_mm: sink, ..Base::default() },
            placement: Placement { turn: 0.0, ..recipe.placement.clone() },
            ..in_print.clone()
        };
        let skin = self.skin.get(&in_print, || Ok(Skin::of(surface, 1.0)))?.as_ref();
        let in_mm = |mesh: &mut Mesh| mesh.transform(Affine3A::from_scale(Vec3::splat(height)));
        let is_automatic = recipe.placement.is_automatic();
        let known = match skin {
            Some(skin) if !is_automatic => {
                let key = Recipe { placement: recipe.placement.untouched(), ..sized.clone() };
                Some(self.by_itself.get(&key, || Ok(skin.footing(by_itself, Some(tolerance), None)))?)
            }
            _ => None,
        };
        let has_fallen = placed.notes.iter().any(|note| matches!(note, Note::NotLevelled { .. }));
        let set_up = || {
            let tip = recipe.placement.tip() * Quat::from_rotation_arc(up, Vec3::Z);
            let up = (tip.inverse() * Vec3::Z).normalize();
            let fits = recipe.placement.level.then_some(tolerance);
            let footing = skin.map(|skin| skin.footing(up, fits, known));
            let is_wide = footing.as_ref().is_none_or(|it| it.underside.is_some_and(|gap| gap <= holds));
            let has_fallen = has_fallen && footing.as_ref().is_some_and(|it| !it.rests);
            let is_lost = is_automatic && has_fallen && up == Vec3::Z;
            let mut mesh = surface.clone();
            let mut legs = Vec::new();
            if let (Some(skin), Some(footing)) = (skin, &footing) {
                let fitted = || footing.feet.iter().filter(|foot| foot.longer != 0.0);
                if fitted().next().is_some() {
                    skin.fit_legs(&mut mesh, footing);
                }
                legs.extend(fitted().map(|foot| FittedLeg::of(skin, foot, tip, height)));
            }
            in_mm(&mut mesh);
            if tip != Quat::IDENTITY {
                mesh.transform(Affine3A::from_quat(tip));
            }
            if sink > 0.0 {
                strengthen_feet(&mut mesh, sink, &limits);
            }
            let (mesh, rest) = if is_trial { (mesh, Vec::new()) } else { lighten(&mesh)? };
            let to_spots =
                Affine3A::from_scale(Vec3::splat(height.recip())) * Affine3A::from_quat(tip.inverse());
            let came_off = left_out(&rest, to_spots);
            let is_steady = footing.as_ref().is_none_or(|it| it.is_steady);
            let feet = footing.map_or(Vec::new(), |footing| footing.feet);
            Ok(OnFeet { mesh, came_off, tip, legs, feet, is_wide, is_steady, is_lost })
        };
        let is_new = self.figure.0.as_ref().is_none_or(|(of, _)| *of != sized);
        let figure = if is_trial && is_new { &mut self.trial } else { &mut self.figure };
        let (figure, subject) = rayon::join(
            || figure.get(&sized, set_up),
            || {
                self.subject.get(&in_photo, || {
                    let mut subject = of_subject.mesh.clone();
                    in_mm(&mut subject);
                    Ok(lighten(&subject)?.0)
                })
            },
        );
        let on_feet = figure?;
        subject?;
        let room = on_feet.mesh.bounds().expect("a figure has points");
        let mut figure = on_feet.mesh.clone();
        let turn = recipe.placement.turn;
        figure.transform(Affine3A::from_rotation_z(turn.to_radians()));
        let layout = layout(&figure, base, &limits)?;
        let stand = Stand {
            height_mm: height,
            turn,
            tip: on_feet.tip,
            legs: on_feet.legs.clone(),
            shift: layout.shift,
            from_model: placed.way,
        };
        let would_stand = |foot: &Foot| {
            let stands = |other: &Foot| other.is(foot) && other.gap <= holds;
            known.is_some_and(|known| known.rests && known.feet.iter().any(stands))
        };
        // Somebody tips a raised paw down to the base, or a snout. That is no foot to stand on.
        let was_raised = |foot: &Foot| known.is_some_and(|known| known.rests) && !would_stand(foot);
        let state_of = |foot: &Foot| match foot.gap {
            gap if gap <= holds => (!was_raised(foot)).then_some(FootState::Stands),
            _ if would_stand(foot) => Some(FootState::Hangs),
            // Whatever is higher only matters if it should stand.
            gap => (gap <= LOW).then_some(FootState::Raised),
        };
        let feet = on_feet.feet.iter().filter_map(|foot| Some((foot, state_of(foot)?)));
        let mut feet: Vec<(StandingFoot, &Foot)> = feet
            .map(|(of, state)| {
                let at = stand.on_finished(of.tip * height);
                let gap = if state == FootState::Stands { 0.0 } else { (of.gap * height - sink).max(0.0) };
                (
                    StandingFoot { at, gap, state, over: layout.beyond(at.xy()), longer: of.longer * height },
                    of,
                )
            })
            .collect();
        let mut held: Vec<&mut (StandingFoot, &Foot)> =
            feet.iter_mut().filter(|(foot, _)| foot.state == FootState::Stands).collect();
        let widths: Vec<(Vec2, f32)> =
            held.iter().map(|(foot, of)| (foot.at.xy(), of.width * height)).collect();
        let beside = layout.beside(&figure, &widths, on_feet.is_wide)?;
        held.iter_mut().zip(&beside.feet).for_each(|((foot, _), over)| foot.over = foot.over.max(*over));
        let feet = feet.into_iter().map(|(foot, _)| foot).collect();
        let standing = Standing {
            feet,
            is_flat: on_feet.is_wide && on_feet.is_steady,
            tipped_degrees: tipped(placed, recipe, up),
            base: layout.base.clone(),
            name: layout.name.clone(),
        };
        let findings = how_it_stands(&standing, &layout, &beside, recipe, on_feet.is_lost);
        Ok(Placing {
            figure,
            came_off: on_feet.came_off.clone(),
            was_tipped: up != Vec3::Z,
            is_lost: on_feet.is_lost,
            room,
            layout,
            stand,
            standing,
            findings,
        })
    }

    /// The surface that the last figure was made from, which was that of this recipe.
    fn after_repairs(&self, recipe: &Recipe) -> Option<&Repaired> {
        let is_thickened = recipe.repairs.iter().any(Repair::is_for_print);
        if is_thickened { self.thickened.known() } else { self.surface.known() }
    }

    /// What happened on the way to a figure.
    fn notes(
        &self,
        recipe: &Recipe,
        stand: &Stand,
        standing: &Standing,
        came_off: Option<Note>,
        was_tipped: bool,
        is_lost: bool,
    ) -> Vec<Note> {
        let height = stand.height_mm;
        let of_repairs = self.after_repairs(recipe).map(|repaired| &repaired.notes);
        let of_place = self.solid.placed.known().map(|placed| &placed.notes);
        let of_body = self.solid.body_in_use().map(|body| &body.notes);
        let notes = of_place.into_iter().chain(of_body).chain(of_repairs).flatten().cloned().chain(came_off);
        let mut notes: Vec<Note> = notes
            .filter(|note| match note {
                // A figure that stands on its feet is level, whatever it would do as a stiff body, and whoever has tipped it
                // by hand knows how it stands.
                Note::NotLevelled { .. } => is_lost,
                Note::Levelled { .. } => !was_tipped,
                _ => true,
            })
            .collect();
        if was_tipped && standing.tipped_degrees >= 1.0 {
            notes.push(Note::Levelled { degrees: standing.tipped_degrees });
        }
        let changes = || stand.legs.iter().map(|leg| leg.longer);
        let (longer, shorter) = (changes().fold(0.0, f32::max), -changes().fold(0.0, f32::min));
        // Otherwise the note would say that they all stand.
        if longer.max(shorter) > 0.0 && !is_lost {
            notes.push(Note::LegsFitted { longer, shorter });
        }
        if let Some(foot) = standing.feet.iter().find(|foot| foot.state == FootState::Raised) {
            notes.push(Note::RaisedFoot { at: stand.spot(foot.at), above: foot.gap });
        }
        for note in &mut notes {
            if let Note::FilledCavities { volume } | Note::JoinedStrands { volume } = note {
                *volume *= f64::from(height).powi(3);
            }
        }
        notes
    }
}

/// The part of a recipe that decides the body, its surface and its size.
fn of_body(recipe: &Recipe) -> Recipe {
    Recipe { placement: recipe.placement.untouched(), base: Base::default(), ..recipe.clone() }
}

/// How far the raw model was tipped so that it stands by itself, in degrees.
fn tipped(placed: &Placed, recipe: &Recipe, up: Vec3) -> f32 {
    if up == Vec3::Z {
        let levelled = placed.notes.iter().find_map(|note| match note {
            Note::Levelled { degrees } => Some(*degrees),
            _ => None,
        });
        return levelled.unwrap_or(0.0);
    }
    placed.came(&recipe.placement).angle_between(up).to_degrees()
}

/// What the first steps have made.
struct Made<'a> {
    placed: &'a Placed,
    /// The direction that points up before anybody tips the figure by hand.
    up: Vec3,
    /// The same if the app sets the figure on its feet, whether the recipe wants that or not.
    by_itself: Vec3,
    /// Length in mm of what is 1 on the body.
    height: f32,
    body: &'a Body,
    /// The part of the recipe that the body depends on.
    made_from: Recipe,
}

impl Solid {
    /// The raw model set upright and its solid body.
    fn get(
        &mut self,
        model: &Mesh,
        recipe: &Recipe,
        begin: &dyn Fn(Step) -> Result<(), FigureError>,
    ) -> Result<Made<'_>, FigureError> {
        let method = recipe.method;
        // Each step is remembered under what it depends on: the recipe with everything else left at its default.
        let untouched = Recipe { placement: recipe.placement.untouched(), ..Recipe::default() };
        let placed = self.placed.get(&untouched, || {
            begin(Step::Place)?;
            place(model, &untouched.placement)
        })?;
        let &Upright { mut up, mut by_itself, height: mut tall } = self.upright.get(&untouched, || {
            let upright = |placed: &Placed| {
                let skin = Skin::of(&placed.mesh, 1.0);
                skin.map_or((Vec3::Z, 1.0), |skin| {
                    let up = skin.upright(placed.came(&untouched.placement)).unwrap_or(Vec3::Z);
                    (up, skin.height(up))
                })
            };
            if recipe.placement.level {
                let (up, height) = upright(placed);
                return Ok(Upright { up, by_itself: up, height });
            }
            let levelled = place(model, &Placement { level: true, ..untouched.placement.clone() })?;
            let back = placed.way * levelled.way.inverse();
            let by_itself = back.transform_vector3(upright(&levelled).0).normalize();
            Ok(Upright { up: Vec3::Z, by_itself, height: 1.0 })
        })?;
        // A figure that was cut flat stands on its cut.
        let mut cuts = recipe.repairs.iter().filter(|repair| repair.cut_direction().is_some());
        if let Some(direction) = cuts.clone().next_back().and_then(Repair::cut_direction) {
            (up, by_itself) = (direction, direction);
        }
        if cuts.any(|cut| matches!(cut, Repair::CutFlat { up: None, .. })) {
            // It comes from a time when no figure was tipped, so its size belongs to the figure as it was then.
            tall = 1.0;
        }
        let height = recipe.height_mm / tall;
        let length = placed.mesh.bounds().map_or(0.0, |bounds| bounds.size().max_element());
        values::check_length(length / tall, recipe.height_mm)?;
        let body = self.body.get(&untouched, || {
            begin(Step::Close)?;
            close(&placed.mesh)
        })?;
        let printed = Recipe { height_mm: height, method, ..untouched.clone() };
        let with_locks =
            self.with_locks.get(&printed, || Ok(join_strands(body, height, method.limits().wall)))?;
        let (body, made_from) = with_locks.as_ref().map_or((body, untouched), |body| (body, printed));
        Ok(Made { placed, up, by_itself, height, body, made_from })
    }

    /// The body that the last figure was made from.
    fn body_in_use(&self) -> Option<&Body> {
        self.with_locks.known().and_then(Option::as_ref).or(self.body.known())
    }
}

/// Which figure a surface belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    /// The one that gets printed.
    Printed,
    /// What a photo should show: nothing of it was thickened.
    InPhoto,
}

fn surface_after(
    repairs: &[Repair],
    shown: Shown,
    placed: &Placed,
    body: &Body,
    height: f32,
    begin: &dyn Fn(Step) -> Result<(), FigureError>,
) -> Result<Repaired, FigureError> {
    let mut printed = body.clone();
    // What a photo should show lacks everything that came off the printed body, and only that. A thin part of the one can
    // be a sturdy one of the other, or a part of something larger. This body also tells where the figure is too thin,
    // because nothing of it was thickened.
    let needs_bare = |repair: &Repair| match repair {
        Repair::Thicken { below_mm, .. } => shown == Shown::InPhoto || below_mm.is_some(),
        _ => false,
    };
    let mut bare = repairs.iter().any(needs_bare).then(|| body.clone());
    let mut strengths = Strengths::default();
    // Those that still hold, each with the thickness that it is about.
    let mut measured: Vec<(f32, Arc<Grid<f32>>)> = Vec::new();
    let mut notes = Vec::new();
    if !repairs.is_empty() {
        begin(Step::Repair)?;
    }
    for (index, repair) in repairs.iter().enumerate() {
        let before = matches!(repair, Repair::Remove { .. }).then(|| printed.cells.clone());
        strengths.0.push(match (repair, &bare) {
            (&Repair::Thicken { below_mm: Some(below), .. }, Some(bare)) => {
                let known = measured.iter().find(|(of, _)| *of == below).map(|(_, known)| known.clone());
                Some(known.unwrap_or_else(|| {
                    let (figure, _) = surface(bare, &placed.mesh, |_| 0.0);
                    let new = Arc::new(thin_places(&figure, &bare.cells, below, height));
                    measured.push((below, new.clone()));
                    new
                }))
            }
            _ => None,
        });
        let has_worked = repair::apply(&mut printed, &repairs[..=index], height, &strengths);
        if matches!(repair, Repair::Remove { .. } | Repair::CloseHole { .. } | Repair::CutFlat { .. }) {
            measured.clear();
        }
        let taken = before.map(|before| minus(&before, &printed.cells));
        if !has_worked {
            notes.push(Note::RepairWithoutEffect { index });
        } else if let Some(taken) = &taken {
            let part = Bounds::of(&taken.centers(|is_gone| is_gone));
            let length = part.map_or(0.0, |part| part.size().max_element() + taken.pitch);
            notes.push(Note::TookOff { index, length });
        }
        match (&mut bare, taken) {
            (Some(bare), Some(taken)) => repair::take_off(bare, &taken),
            (Some(bare), None) if !repair.is_for_print() => {
                _ = repair::apply(bare, &repairs[..=index], height, &strengths)
            }
            _ => {}
        }
    }
    begin(Step::Surface)?;
    let (body, thickened) = match (bare, shown) {
        (Some(bare), Shown::InPhoto) => (bare, &[][..]),
        _ => (printed, repairs),
    };
    let (mut mesh, follows) = {
        let added = repair::added(thickened, 0.0, &strengths);
        surface(&body, &placed.mesh, |place| added(place) / height)
    };
    polish(&mut mesh, &follows, repairs);
    Ok(Repaired { mesh, notes, strengths })
}

impl<T> Latest<T> {
    fn known(&self) -> Option<&T> {
        self.0.as_ref().map(|(_, made)| made)
    }

    /// The remembered result if it was made from the same recipe, else a new one.
    fn get(
        &mut self,
        recipe: &Recipe,
        make: impl FnOnce() -> Result<T, FigureError>,
    ) -> Result<&T, FigureError> {
        if self.0.as_ref().is_none_or(|(of, _)| of != recipe) {
            self.0 = None;
            self.0 = Some((recipe.clone(), make()?));
        }
        Ok(&self.0.as_ref().expect("it was just made").1)
    }
}

/// Adds material around the feet, where a figure breaks off its base first. It fades out with the height above the base.
/// `sink` is how deep the feet stand in it, in mm. The soles stay where they are.
fn strengthen_feet(figure: &mut Mesh, sink: f32, limits: &Limits) {
    let Some(Bounds { min, max }) = figure.bounds() else { return };
    let base = min.z + sink;
    // A small figure is no foot all over: its head keeps its shape.
    let zone = limits.foot_zone.min(0.5 * (max.z - base));
    let normals = figure.normals();
    figure.positions.par_iter_mut().zip(normals).for_each(|(point, normal)| {
        *point += normal * limits.foot_boost * (1.0 - (point.z - base) / zone).clamp(0.0, 1.0);
        point.z = point.z.max(min.z);
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use miniaturist_geometry::{
        glam::{vec2, vec3},
        solid::{difference, union},
    };

    use super::*;
    use crate::{
        Finding, FindingKind, Method, Severity,
        shapes::{ball, block, damaged, ellipsoid, raw, rod},
    };

    /// Raw model of a long, low animal, which takes few cells. Its hind legs are thin at the ankle.
    fn raw_model(ankle: f32) -> Mesh {
        let leg = |x, y| rod(vec2(x, y), [0.0, 12.0], 1.8);
        let parts = [
            ellipsoid(Vec3::Z * 12.0, Vec3::new(40.0, 5.5, 5.0)),
            ball(Vec3::new(38.0, 0.0, 17.0), 5.0),
            leg(28.0, -3.2),
            leg(28.0, 3.2),
            rod(vec2(-28.0, -3.2), [6.0, 12.0], 1.8),
            rod(vec2(-28.0, 3.2), [6.0, 12.0], 1.8),
            rod(vec2(-28.0, -3.2), [0.0, 8.0], ankle),
            rod(vec2(-28.0, 3.2), [0.0, 8.0], ankle),
        ];
        raw(&union(&parts.each_ref()).unwrap())
    }

    /// The height at which this animal is as large as its raw model.
    const HEIGHT: f32 = 22.0;

    fn recipe() -> Recipe {
        Recipe { height_mm: HEIGHT, ..Recipe::default() }
    }

    #[test]
    fn repeats_only_what_a_change_needs() {
        let mut maker = Maker::new(Arc::new(damaged(&raw_model(1.8))));
        let mut make = |recipe: &Recipe| {
            let steps = RefCell::new(Vec::new());
            let write_down = |step| {
                steps.borrow_mut().push(step);
                true
            };
            (maker.make(recipe, &write_down).unwrap(), steps.take())
        };
        let mut recipe = recipe();
        let (first, steps) = make(&recipe);
        assert_eq!(steps, [Step::Place, Step::Close, Step::Surface, Step::Base, Step::Check]);
        assert!(first.report.passed, "{:?}", first.report);
        assert!(first.finished.surface().is_closed() && first.finished.body_labels().1 == 1);

        // The figure stands on its base where it says it does.
        let (whole, subject) = (first.finished.bounds().unwrap(), first.subject.bounds().unwrap());
        assert!(whole.min.z.abs() < 1e-3 && subject.min.z.abs() < 0.01 && first.base_top == 4.0);
        assert!((subject.size().z - HEIGHT).abs() < 0.1, "{} mm high", subject.size().z);
        let [floor, top] = [0.0, 1.0].map(|z| first.stand.place(Spot { x: 0.0, y: 0.0, z }));
        assert!((floor.z - 3.0).abs() < 0.01 && (top.z - whole.max.z).abs() < 0.1);

        recipe.base.name = "Mo".into();
        recipe.placement.turn = 30.0;
        recipe.height_mm = 25.0;
        let (smaller, steps) = make(&recipe);
        assert_eq!(steps, [Step::Base, Step::Check]);
        assert!((smaller.subject.bounds().unwrap().size().z - 25.0).abs() < 0.1);

        recipe.repairs.push(Repair::Remove { at: Spot { x: 0.0, y: 0.0, z: 5.0 } });
        let (repaired, steps) = make(&recipe);
        assert_eq!(steps, [Step::Repair, Step::Surface, Step::Base, Step::Check]);
        assert_eq!(repaired.notes.last(), Some(&Note::RepairWithoutEffect { index: 0 }));
        assert_eq!(repaired.finished, smaller.finished);
    }

    #[test]
    fn neither_the_base_nor_a_turn_changes_what_the_check_finds() {
        let mut maker = Maker::new(Arc::new(raw_model(1.0)));
        let mut found = |base: Base, turn| {
            let placement = Placement { turn, ..Placement::default() };
            let Figure { report, stand, .. } =
                maker.make(&Recipe { base, placement, ..recipe() }, &|_| true).unwrap();
            let places = report.findings.iter().map(|it| it.at).chain(report.thinnest_leg.map(|leg| leg.1));
            let spots: Vec<Vec3> = places.map(|at| stand.spot(at).to_mm(1.0)).collect();
            (report.findings.into_iter().map(|it| it.kind).collect::<Vec<_>>(), spots)
        };
        let (kinds, spots) = found(Base::default(), 0.0);
        assert!(!kinds.is_empty());
        for (base, turn) in [
            (Base { name: "Mo".into(), ..Base::default() }, 0.0),
            (Base { shape: BaseShape::Rectangle, height_mm: 6.3, margin_mm: 3.7, ..Base::default() }, 0.0),
            (Base::default(), 33.0),
        ] {
            let (same_kinds, same_spots) = found(base, turn);
            assert_eq!(same_kinds, kinds);
            let apart = spots.iter().zip(&same_spots).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
            assert!(apart < 1e-4, "{spots:?} and {same_spots:?}");
        }
    }

    #[test]
    fn tells_what_hung_by_a_thread() {
        let thread = rod(vec2(0.1, 0.1), [15.0, 20.0], 0.01);
        let model = union(&[&raw_model(1.5), &thread, &ball(Vec3::Z * 20.0, 1.5)]).unwrap();
        let figure = Maker::new(Arc::new(model)).make(&recipe(), &|_| true).unwrap();
        let [Note::LooseParts { count: 1, at, length }] = figure.notes[..] else {
            panic!("{:?}", figure.notes)
        };
        assert!((length - 3.0 / 22.0).abs() < 0.02 && (at.z - 20.0 / 22.0).abs() < 0.01, "{at:?}, {length}");
        let middle = figure.stand.place_in_model(at);
        assert!(middle.distance(Vec3::Z * 20.0) < 0.2, "{middle}");
    }

    #[test]
    fn a_coat_is_joined_only_where_its_strands_are_too_thin() {
        let strand = |i: i32| {
            let at = vec2((i / 2) as f32 * 1.5 - 12.0, (i % 2) as f32 * 1.6 - 0.8);
            rod(at, [2.5, 9.0], 0.35)
        };
        let parts: Vec<Mesh> = [raw_model(1.8)].into_iter().chain((0..30).map(strand)).collect();
        let model = Arc::new(union(&parts.iter().collect::<Vec<_>>()).unwrap());
        let mut maker = Maker::new(model.clone());
        let small = maker.make(&recipe(), &|_| true).unwrap();
        let [Note::JoinedStrands { volume }] = small.notes[..] else { panic!("{:?}", small.notes) };
        assert!((80.0..160.0).contains(&volume), "{volume} mm³");

        let recipe = Recipe { height_mm: 2.5 * HEIGHT, ..recipe() };
        let large = maker.make(&recipe, &|_| true).unwrap();
        assert!(!large.notes.iter().any(|note| matches!(note, Note::JoinedStrands { .. })));
        assert_eq!(large.finished, Maker::new(model).make(&recipe, &|_| true).unwrap().finished);
    }

    #[test]
    fn only_the_lower_half_of_a_small_figure_gets_stronger() {
        let limits = Method::PrintService.limits();
        let before = ball(vec3(0.0, 0.0, 5.0), 5.0);
        let mut figure = before.clone();
        strengthen_feet(&mut figure, 1.0, &limits);
        let moved = |i: usize| figure.positions[i].distance(before.positions[i]);
        let highest = |from: f32| {
            let points = (0..before.positions.len()).filter(|&i| before.positions[i].z > from);
            points.map(moved).fold(0.0, f32::max)
        };
        assert!(highest(5.5) < 1e-6 && (highest(0.5) - limits.foot_boost).abs() < 0.1);
        assert_eq!(figure.bounds().unwrap().min.z, before.bounds().unwrap().min.z);
    }

    #[test]
    fn a_narrow_space_under_the_belly_is_filled() {
        let belly = block(vec3(-20.0, -8.0, 0.0), vec3(20.0, 8.0, 20.0));
        let space = block(vec3(-10.0, -0.4, -1.0), vec3(10.0, 0.4, 6.0));
        let model = raw(&difference(&belly, &space).unwrap());
        // So much is added around the feet that the walls of the space go through each other.
        let recipe = Recipe { height_mm: 20.0, method: Method::PrintService, ..Recipe::default() };
        let figure = Maker::new(Arc::new(model)).make(&recipe, &|_| true).unwrap();
        assert!(figure.report.passed && figure.report.findings.is_empty(), "{:?}", figure.report);
    }

    #[test]
    fn suggestions_cure_one_by_one_and_all_together() {
        let mut maker = Maker::new(Arc::new(raw_model(0.5)));
        let mut check = |repairs: &[Repair]| {
            maker.make(&Recipe { repairs: repairs.to_vec(), ..recipe() }, &|_| true).unwrap().report
        };
        let thin_legs = |report: &PrintReport| {
            let is_thin_leg = |finding: &&Finding| matches!(finding.kind, FindingKind::ThinLeg { .. });
            report.findings.iter().filter(is_thin_leg).count()
        };
        let suggestions = |report: &PrintReport| -> Vec<Repair> {
            report.findings.iter().filter_map(|finding| finding.suggestion?.repair()).collect()
        };
        let weak = check(&[]);
        assert_eq!((weak.passed, weak.findings[0].severity, thin_legs(&weak)), (false, Severity::Fails, 2));
        let suggested = suggestions(&weak);
        assert_eq!(thin_legs(&check(&suggested[..1])), 1);
        let cured = check(&suggested);
        assert!(cured.findings.is_empty() && cured.passed, "{cured:?}");

        // Also if an earlier repair added too little.
        let Repair::Thicken { at, radius, .. } = suggested[0] else { unreachable!() };
        let mut repairs = vec![Repair::Thicken { at, radius, by_mm: 0.4, below_mm: None }];
        let better = check(&repairs);
        assert_eq!(thin_legs(&better), 2);
        repairs.extend(suggestions(&better));
        let cured = check(&repairs);
        assert!(cured.findings.is_empty(), "{cured:?}");

        // Reports are kept in files.
        let kept = serde_json::to_value(&weak).unwrap();
        assert_eq!(serde_json::from_value::<PrintReport>(kept).unwrap(), weak);
    }

    #[test]
    fn tells_how_much_a_repair_took_off() {
        // A thin rod stands out of the back by 8 mm.
        let rod = rod(vec2(0.0, 0.0), [14.0, 25.0], 0.7);
        let mut maker = Maker::new(Arc::new(raw(&union(&[&raw_model(1.8), &rod]).unwrap())));
        let remove = Repair::Remove { at: Spot { x: 0.0, y: 0.0, z: 0.9 } };
        let figure = maker.make(&Recipe { repairs: vec![remove], ..recipe() }, &|_| true).unwrap();
        let taken = figure.notes.iter().find_map(|note| match note {
            Note::TookOff { index: 0, length } => Some(length * 25.0),
            _ => None,
        });
        assert!(taken.is_some_and(|length| (length - 8.0).abs() < 0.8), "{taken:?}");
    }

    #[test]
    fn a_photo_is_compared_with_what_was_there_before_anything_was_thickened() {
        let mut maker = Maker::new(Arc::new(raw_model(0.5)));
        let mut make = |repairs| maker.make(&Recipe { repairs, ..recipe() }, &|_| true).unwrap();
        let cut = Repair::CutFlat { height: 0.05, up: None };
        let weak = make(vec![cut]);
        let suggested = weak.report.findings.iter().filter_map(|finding| finding.suggestion?.repair());
        let strong = make([cut].into_iter().chain(suggested).collect());
        // Of one hind leg, 2 mm above the base.
        let width = |mesh: &Mesh, base_top: f32| {
            let is_ankle = |p: &&Vec3| p.x < -20.0 && p.y > 0.0 && (p.z - base_top - 2.0).abs() < 0.5;
            let places: Vec<Vec3> = mesh.positions.iter().filter(is_ankle).copied().collect();
            Bounds::of(&places).unwrap().size().y
        };
        let [weak_leg, strong_leg] = [&weak.finished, &strong.finished].map(|mesh| width(mesh, 4.0));
        // Its soles are 1 mm deep in the base.
        let bare = width(&weak.subject, 4.0 - weak.stand.shift.z);
        // Every foot on a base gets a little stronger, even without a repair.
        assert!(bare + 0.1 < weak_leg && weak_leg + 0.9 < strong_leg, "{bare}, {weak_leg}, {strong_leg}");
        assert_eq!(weak.subject, strong.subject);
        // Without a base, nothing breaks off it.
        let base = Base { shape: BaseShape::None, ..Base::default() };
        let alone = maker.make(&Recipe { base, ..recipe() }, &|_| true).unwrap();
        let [bare, printed] = [&alone.subject, &alone.finished].map(|mesh| width(mesh, 0.0));
        assert!((bare - printed).abs() < 0.01, "{bare} and {printed}");
    }

    #[test]
    fn a_photo_should_show_no_part_that_came_off_after_it_was_thickened() {
        // A thin rod with a thorn stands out of the back.
        let thin = rod(vec2(0.0, 0.0), [14.0, 25.0], 0.45);
        let thorn = block(vec3(0.0, -0.2, 21.0), vec3(3.0, 0.2, 21.4));
        let mut maker = Maker::new(Arc::new(raw(&union(&[&raw_model(1.8), &thin, &thorn]).unwrap())));
        let at = Spot { x: 0.063, y: 0.0, z: 0.85 };
        // Whether the end of the rod is there on the print and in the photo.
        let mut is_there = |repairs: Vec<Repair>| {
            let figure = maker.make(&Recipe { height_mm: 25.0, repairs, ..recipe() }, &|_| true).unwrap();
            let mut shown = figure.subject.clone();
            shown = figure.stand.set_up(&shown);
            let has_end = |mesh: &Mesh| mesh.positions.iter().any(|p| p.x.abs() < 6.0 && p.z > 26.0);
            [has_end(&figure.finished), has_end(&shown)]
        };
        let thicken = |by_mm| Repair::Thicken { at, radius: 0.4, by_mm, below_mm: None };
        let remove = Repair::Remove { at };
        assert_eq!(is_there(vec![thicken(1.5)]), [true, true]);
        // Close enough to the thickened rod, but too far away from the thin one.
        let beside = Repair::Remove { at: Spot { y: 0.11, ..at } };
        assert_eq!(is_there(vec![beside]), [true, true]);
        assert_eq!(is_there(vec![thicken(1.5), beside]), [false, false]);
        // So thick that it is no thin part any more.
        assert_eq!(is_there(vec![thicken(3.0), remove]), [true, true]);
        // What is thickened later doesn't matter.
        assert_eq!(is_there(vec![remove, thicken(1.5)])[1], is_there(vec![remove])[1]);
    }

    #[test]
    fn stops_and_goes_on_with_the_same_result() {
        let model = Arc::new(damaged(&raw_model(1.8)));
        let mut maker = Maker::new(model.clone());
        for stop_at in [Step::Surface, Step::Base] {
            assert!(matches!(maker.make(&recipe(), &|step| step != stop_at), Err(FigureError::Stopped)));
        }
        let figure = maker.make(&recipe(), &|_| true).unwrap();
        // Whatever the number of threads, too.
        let one_thread = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let alone = one_thread.install(|| Maker::new(model).make(&recipe(), &|_| true).unwrap());
        assert!(figure.finished == alone.finished && figure.report == alone.report);
    }

    #[test]
    fn wrong_values_are_refused_before_any_step() {
        let recipe = Recipe { height_mm: 3.0, ..Recipe::default() };
        let result = Maker::new(Arc::default()).make(&recipe, &|step| panic!("{step:?}"));
        assert!(matches!(result, Err(FigureError::OutOfRange { name: "height_mm", .. })));
        let nothing = Maker::new(Arc::default()).make(&Recipe::default(), &|_| true);
        assert!(matches!(nothing, Err(FigureError::Model(_))));
    }

    #[test]
    fn a_snake_is_made_at_a_height_that_fits_it() {
        let mut maker = Maker::new(Arc::new(raw(&ellipsoid(Vec3::ZERO, Vec3::new(60.0, 4.0, 3.0)))));
        // Its length is known after the first step.
        let error = maker.make(&Recipe::default(), &|step| step == Step::Place).unwrap_err();
        assert!(matches!(error, FigureError::TooLong { .. }), "{error}");
        let figure = maker.make(&Recipe { height_mm: 6.0, ..Recipe::default() }, &|_| true).unwrap();
        assert!(figure.report.passed && figure.report.findings.is_empty(), "{:?}", figure.report);
    }
}
