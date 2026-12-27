//! The base and the name on it.

use miniaturist_figure::{Base, BaseShape, FigureError, LARGEST_LETTERS, Recipe};

use crate::{
    Answer, Caller, Engine,
    changes::replaced,
    operations::SetBase,
    pictures::Side,
    refused::Refused,
    words::{self, mm},
    work::Work,
};

impl Engine {
    pub(crate) fn set_base(&self, input: &SetBase, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let done = self.change(&input.project, by, work, |_, state| edit(&mut state.recipe, input))?;
        self.outcome(&input.project, work, &done, |finished| {
            let Some(finished) = finished else { return Ok(Vec::new()) };
            let (view, known) = (finished.view()?, &finished.known);
            let name = known.facts.standing.name.as_ref();
            let side = match name {
                Some(name) if name.turn != 0.0 => Side::new(name.turn, 20.0, "the side of the name"),
                _ => Side::new(0.0, 20.0, "the viewer's side"),
            };
            let mut shown = vec![known.slot.picture("figure", "finished figure", view.from(&[side]))?];
            if let Some(name) = name {
                let picture = view.name_on_base(known.facts.base_top, name);
                shown.push(known.slot.picture("name", "name on the base, from above", picture)?);
            }
            Ok(shown)
        })
    }
}

/// Changes base and name, or lets the app set parts by itself again, and says how.
pub(crate) fn edit(recipe: &mut Recipe, input: &SetBase) -> Result<String, Refused> {
    let nothing = SetBase { project: input.project.clone(), ..SetBase::default() };
    if *input == nothing {
        return Err(
            "Name what to change: shape, name, font, height_mm, length_mm, width_mm, move_mm, margin_mm, \
                    sink_mm, letter_mm, name_length_mm, name_turn, name_at_mm, relief_mm or automatic."
                .into(),
        );
    }
    let mut what = Vec::new();
    for &part in &input.automatic {
        let before = recipe.clone();
        recipe.make_automatic(part);
        if *recipe != before {
            what.push(format!("made the {} automatic again", words::word(part)));
        }
    }
    let base = &mut recipe.base;
    if replaced(&mut base.shape, &input.shape) {
        what.push(match base.shape {
            BaseShape::None => "took the base away".into(),
            shape => format!("made the base {}", words::word(shape)),
        });
    }
    if replaced(&mut base.name, &input.name.as_ref().map(|name| name.trim().to_owned())) {
        what.push(match base.name.as_str() {
            "" => "took the name off the base".into(),
            name => format!("wrote \"{name}\" on the base"),
        });
    }
    if replaced(&mut base.font, &input.font) {
        what.push(format!("set the typeface to {}", words::word(base.font)));
    }
    if replaced(&mut base.height_mm, &input.height_mm) {
        what.push(format!("made the base {} high", mm(base.height_mm)));
    }
    let is_long = replaced(&mut base.length_mm, &input.length_mm.map(Some));
    let is_wide = replaced(&mut base.width_mm, &input.width_mm.map(Some));
    what.extend(match (base.length_mm.filter(|_| is_long), base.width_mm.filter(|_| is_wide)) {
        (Some(length), Some(width)) => {
            Some(format!("made the base {} x {}", words::number(length), mm(width)))
        }
        (Some(length), None) => Some(format!("made the base {} long", mm(length))),
        (None, Some(width)) => Some(format!("made the base {} wide", mm(width))),
        (None, None) => None,
    });
    if replaced(&mut base.move_mm, &input.move_mm) {
        what.push(match base.move_mm {
            [0.0, 0.0] => "put the base back under the feet".into(),
            by => format!("moved the base by {}", words::pair(by)),
        });
    }
    if replaced(&mut base.margin_mm, &input.margin_mm) {
        what.push(format!("set the distance to the rim to {}", mm(base.margin_mm)));
    }
    if replaced(&mut base.sink_mm, &input.sink_mm) {
        what.push(format!("sank the figure {} into the base", mm(base.sink_mm)));
    }
    if base.shape == BaseShape::None && input.name.as_ref().is_some_and(|name| !name.trim().is_empty()) {
        return Err("A name needs a base. Choose a base or take out the name.".into());
    }
    let letter = letters(recipe, input)?;
    let base = &mut recipe.base;
    if replaced(&mut base.letter_mm, &letter.map(Some)) {
        what.push(match (input.name_length_mm, base.letter_mm) {
            (Some(length), _) => format!("made the name {} long", mm(length)),
            (None, letter) => format!("made the letters {} high", mm(letter.unwrap_or_default())),
        });
    }
    if replaced(&mut base.name_at_mm, &input.name_at_mm.map(Some)) {
        what.push("moved the name".into());
    } else if input.name_turn.is_some() && input.name_at_mm.is_none() && base.name_at_mm.take().is_some() {
        what.push("put the name at the edge".into());
    }
    if replaced(&mut base.name_turn, &input.name_turn.map(Some)) {
        what.push(format!(
            "turned the name so that it reads {}",
            words::read_from(base.name_turn.unwrap_or(0.0))
        ));
    }
    if replaced(&mut base.relief_mm, &input.relief_mm.map(Some)) {
        what.push(format!("raised the name by {}", mm(base.relief_mm.unwrap_or_default())));
    }
    let before = recipe.base.clone();
    recipe.follow()?;
    // What somebody has asked for is refused if it can't be, and not changed in silence.
    let base = &mut recipe.base;
    base.letter_mm = letter.or(base.letter_mm);
    base.sink_mm = input.sink_mm.unwrap_or(base.sink_mm);
    what.extend(followed(&before, base));
    Ok(what.join(", "))
}

/// Tells which values had to follow a change: letters that were too small for it, and a figure that stood too deep.
pub(crate) fn followed(before: &Base, now: &Base) -> Vec<String> {
    let letter = now.letter_mm.filter(|_| now.letter_mm != before.letter_mm && !now.name.is_empty());
    let told = [
        letter.map(|letter| format!("so the letters are now {} high", mm(letter))),
        (now.sink_mm != before.sink_mm).then(|| format!("so the figure now stands {} deep", mm(now.sink_mm))),
    ];
    told.into_iter().flatten().collect()
}

/// The height of the letters that somebody has asked for, or that gives the length they have asked for.
fn letters(recipe: &Recipe, input: &SetBase) -> Result<Option<f32>, Refused> {
    /// The most that can be asked for, in mm.
    const LONGEST: f32 = 500.0;
    let length = match (input.letter_mm, input.name_length_mm) {
        (None, None) => return Ok(None),
        (Some(_), Some(_)) => return Err("Give either letter_mm or name_length_mm, not both.".into()),
        _ if recipe.base.name.is_empty() => {
            return Err("There is no name on the base yet. Give it one with name.".into());
        }
        (Some(letter), None) => return Ok(Some(letter)),
        (None, Some(length)) => length,
    };
    let smallest = recipe.smallest_letters()?.unwrap_or_default();
    let [shortest, longest] =
        [recipe.name_length(smallest)?, recipe.name_length(LARGEST_LETTERS)?.min(LONGEST)];
    // Rounded so that both numbers work.
    let [from, to] = [(shortest * 10.0).ceil() / 10.0, (longest * 10.0).floor() / 10.0];
    if !(from..=to).contains(&length) {
        let (name, what, unit) = ("name_length_mm", "The length of the name", " mm");
        return Err(FigureError::OutOfRange { name, what, value: length, from, to, unit }.into());
    }
    Ok(Some(recipe.letters_for(length)?))
}
