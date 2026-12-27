//! Which values a recipe may hold.

use miniaturist_geometry::glam::Vec3;

use crate::{FigureError, Placement, Recipe, Repair, base};

/// Largest reach of a repair, as part of the figure's height.
pub const WIDEST: f32 = 0.5;

/// Most material that a repair may add, in mm.
pub const THICKEST: f32 = 5.0;

/// Height of the lowest figure in mm, for snakes and flounders.
const LOWEST: f32 = 5.0;

/// Farther, a figure can't be tipped by hand, in degrees.
const STEEPEST: f32 = 45.0;

/// Length of the longest figure in mm. Large home printers have that much room.
pub(crate) const LONGEST: f32 = 500.0;

/// Refuses values that can't lead to a figure, before any slow step begins.
pub(crate) fn check(recipe: &Recipe) -> Result<(), FigureError> {
    within("height_mm", "The height of the figure", recipe.height_mm, LOWEST, 300.0, " mm")?;
    within("turn", "The turn on the base", recipe.placement.turn, -360.0, 360.0, " degrees")?;
    let Placement { tip_lengthwise, tip_sideways, .. } = recipe.placement;
    within("tip_lengthwise", "The tip lengthwise", tip_lengthwise, -STEEPEST, STEEPEST, " degrees")?;
    within("tip_sideways", "The tip sideways", tip_sideways, -STEEPEST, STEEPEST, " degrees")?;
    base::check(&recipe.base, recipe.height_mm, &recipe.method.limits())?;
    recipe.repairs.iter().enumerate().try_for_each(|(i, repair)| {
        check_repair(repair).map_err(|error| FigureError::Recipe(format!("Repair {}: {error}", i + 1)))
    })
}

fn check_repair(repair: &Repair) -> Result<(), FigureError> {
    let (at, radius) = match *repair {
        Repair::Remove { at } => (Some(at), None),
        Repair::CloseHole { at, radius } => (Some(at), Some(radius)),
        Repair::Thicken { at, radius, by_mm, below_mm } => {
            within("by_mm", "The added material", by_mm, 0.1, THICKEST, " mm")?;
            if let Some(below) = below_mm {
                within("below_mm", "The wanted thickness", below, 0.1, THICKEST, " mm")?;
            }
            (Some(at), Some(radius))
        }
        Repair::Smooth { at, radius, strength } => {
            within("strength", "The strength", strength, 0.0, 1.0, "")?;
            (Some(at), Some(radius))
        }
        Repair::CutFlat { height, up } => {
            within("height", "The height of the cut as part of the figure's height", height, 0.0, 0.5, "")?;
            if up.is_some_and(|up| Vec3::from(up).try_normalize().is_none()) {
                return Err(FigureError::Recipe("the direction of the cut is none.".into()));
            }
            (None, None)
        }
    };
    if let Some(radius) = radius {
        within("radius", "The reach as part of the figure's height", radius, 0.001, WIDEST, "")?;
    }
    if at.is_some_and(|at| !at.to_mm(1.0).is_finite()) {
        return Err(FigureError::Recipe("the place isn't given in finite numbers.".into()));
    }
    Ok(())
}

/// Refuses a height in mm that makes the figure too long to print. `length` is its longest side as part of its height.
pub(crate) fn check_length(length: f32, height: f32) -> Result<(), FigureError> {
    let highest = LONGEST / length;
    if highest < LOWEST {
        return Err(FigureError::Model("it is flat".into()));
    }
    if height <= highest {
        return Ok(());
    }
    let highest_mm = (highest * 10.0).floor() / 10.0;
    Err(FigureError::TooLong { height_mm: height, length_mm: length * height, highest_mm })
}

/// Refuses a value outside of a range, which includes both ends. `name` is what the recipe calls it.
pub(crate) fn within(
    name: &'static str,
    what: &'static str,
    value: f32,
    from: f32,
    to: f32,
    unit: &'static str,
) -> Result<(), FigureError> {
    if (from..=to).contains(&value) {
        return Ok(());
    }
    // Limits that were worked out can be a tiny bit off.
    let [from, to] = [from, to].map(|limit| (limit * 1000.0).round() / 1000.0);
    Err(FigureError::OutOfRange { name, what, value, from, to, unit })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Base, Spot};

    #[test]
    fn says_which_value_is_wrong_and_what_works() {
        let at = Spot { x: 0.0, y: 0.0, z: 0.5 };
        let nowhere = Spot { x: f32::NAN, ..at };
        let height = |height_mm| Recipe { height_mm, ..Recipe::default() };
        let repair = |repair| Recipe {
            repairs: vec![Repair::CutFlat { height: 0.1, up: None }, repair],
            ..Recipe::default()
        };
        let turn =
            Recipe { placement: Placement { turn: 400.0, ..Placement::default() }, ..Recipe::default() };
        let thin =
            Recipe { base: Base { height_mm: 3.1, sink_mm: 3.0, ..Base::default() }, ..Recipe::default() };
        let placement = Placement { tip_lengthwise: 46.0, ..Placement::default() };
        let tipped = Recipe { placement, ..Recipe::default() };
        for (recipe, hint) in [
            (height(500.0), "The height of the figure has to be between 5 and 300 mm, not 500 mm."),
            (height(f32::NAN), "not NaN mm"),
            (turn, "between -360 and 360 degrees"),
            (thin, "between 0.3 and 2.6 mm, not 3 mm"),
            (tipped, "The tip lengthwise has to be between -45 and 45 degrees, not 46 degrees."),
            (repair(Repair::CutFlat { height: 0.1, up: Some([0.0; 3]) }), "the direction of the cut is none"),
            (repair(Repair::Remove { at: nowhere }), "Repair 2: the place isn't given in finite numbers."),
            (repair(Repair::CutFlat { height: 0.9, up: None }), "Repair 2: The height of the cut"),
            (repair(Repair::CloseHole { at, radius: 2.0 }), "between 0.001 and 0.5, not 2."),
            (
                repair(Repair::Thicken { at, radius: 0.1, by_mm: 9.0, below_mm: None }),
                "between 0.1 and 5 mm, not 9 mm",
            ),
            (repair(Repair::Smooth { at, radius: 0.1, strength: 2.0 }), "between 0 and 1, not 2"),
        ] {
            let error = check(&recipe).expect_err(hint).to_string();
            assert!(error.contains(hint), "{error}");
        }
        let good =
            [Repair::Remove { at }, Repair::Thicken { at, radius: 0.5, by_mm: 0.1, below_mm: Some(1.2) }];
        assert!(check(&Recipe { repairs: good.to_vec(), ..height(300.0) }).is_ok());
    }

    #[test]
    fn says_how_high_a_snake_can_be() {
        assert!(check_length(1.4, 300.0).is_ok() && check_length(37.5, 13.3).is_ok());
        let error = check_length(37.5, 70.0).unwrap_err().to_string();
        assert!(error.contains("2625 mm long") && error.contains("at a height of 13.3 mm"), "{error}");
        assert!(matches!(check_length(200.0, 5.0), Err(FigureError::Model(_))));
    }
}
