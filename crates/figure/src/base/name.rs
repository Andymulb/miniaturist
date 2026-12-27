//! What makes a name fit that reaches over the edge of its base or under the figure.

use std::f32::consts::TAU;

use miniaturist_geometry::{Mesh, glam::Vec2};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Layout, TOO_CLOSE, layout};
use crate::{Base, Limits, section::Section};

/// Size, direction and place of a name as they have to be so that it fits. `None` stands for what the app chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NameFit {
    /// See [`Base::letter_mm`].
    pub letter_mm: Option<f32>,
    /// See [`Base::name_turn`].
    pub name_turn: Option<f32>,
    /// See [`Base::name_at_mm`].
    pub name_at_mm: Option<[f32; 2]>,
}

impl NameFit {
    pub(crate) fn apply(self, base: &mut Base) {
        (base.letter_mm, base.name_turn, base.name_at_mm) = (self.letter_mm, self.name_turn, self.name_at_mm);
    }
}

/// The smallest change that makes the name fit: moves it as little as possible, or lets the app choose its place and
/// direction, or at last its size as well.
pub(crate) fn fitting(made: &Layout, figure: &Mesh, base: &Base, limits: &Limits) -> NameFit {
    let now = NameFit { letter_mm: base.letter_mm, name_turn: base.name_turn, name_at_mm: base.name_at_mm };
    let moved = (now.name_at_mm.or(now.name_turn.map(|_| [0.0; 2])))
        .and_then(|_| made.free_place(figure))
        .map(|at| NameFit { name_at_mm: Some(at.into()), ..now });
    let at_the_rim = NameFit { letter_mm: now.letter_mm, ..NameFit::default() };
    let works = |fit: &NameFit| {
        let mut base = base.clone();
        fit.apply(&mut base);
        layout(figure, &base, limits)
            .is_ok_and(|made| made.name.is_some_and(|name| !name.is_over() && !name.is_covered))
    };
    moved.into_iter().chain([at_the_rim]).find(works).unwrap_or_default()
}

impl Layout {
    /// The nearest middle for the name where nothing of it is over the edge or close to the figure.
    fn free_place(&self, figure: &Mesh) -> Option<Vec2> {
        let ((plate, under), letters, name) =
            (self.plate.as_ref()?, self.letters.as_ref()?, self.name.as_ref()?);
        // Coarse enough that even the largest base has few cells.
        let cell = (plate.half.max_element() / 80.0).max(0.4);
        let size = (2.0 * plate.half / cell).ceil().as_uvec2() + 1;
        let origin = plate.middle - plate.half;
        let sections = self.sections(figure, name.relief);
        let is_free = |i: usize| {
            let (x, y) = (i as u32 % size.x, i as u32 / size.x);
            let place = origin + (Vec2::new(x as f32, y as f32) + 0.5) * cell;
            let on_figure = under.place(place);
            plate.beyond(place, super::Plate::ROUNDING) == 0.0
                && !sections.iter().any(|section| section.is_near(on_figure, TOO_CLOSE + 0.71 * cell))
        };
        let free: Vec<bool> = (0..size.element_product() as usize).into_par_iter().map(is_free).collect();
        let fits = |by: Vec2| {
            letters.places.iter().all(|&place| {
                let at = ((place + by - origin) / cell).floor();
                let is_inside = at.cmpge(Vec2::ZERO).all() && at.cmplt(size.as_vec2()).all();
                is_inside && free[at.y as usize * size.x as usize + at.x as usize]
            })
        };
        /// As fine as somebody can place it by hand.
        const STEP: f32 = 0.5;
        let far = 2.0 * plate.half.length();
        let steps = 1..(far / STEP) as u32;
        let around =
            |step: u32| (0..48).map(move |i| Vec2::from_angle(i as f32 / 48.0 * TAU) * step as f32 * STEP);
        let by = steps.into_par_iter().find_map_first(|step| around(step).find(|&by| fits(by)))?;
        let at = name.at + under.place(by) - under.place(Vec2::ZERO);
        Some((at * 10.0).round() / 10.0)
    }

    /// The figure where letters of this height would touch it.
    pub(super) fn sections(&self, figure: &Mesh, relief: f32) -> [Section; 3] {
        [0.05, relief / 2.0, relief].map(|z| Section::of(figure, self.top + z - self.shift.z))
    }
}
