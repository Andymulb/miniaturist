//! From a name to the outline of its letters.

use harfrust::{Buffer, ShapeOptions, ShaperFont};
use i_overlay::i_float::int::point::IntPoint;
use miniaturist_geometry::glam::Vec2;
use skrifa::{DrawMemory, GlyphId, PathSink, ScalerFont};

use super::{
    Font,
    outline::{Outline, narrowest_counter, narrowest_stroke, points, unite},
};
use crate::FigureError;

/// Steps of the grid per em, the size of the type. One step is about 0.0001 mm on a finished base.
pub(super) const EM: f32 = 100_000.0;

/// How far the straight pieces of an outline may lie beside its curves, in em.
const TOLERANCE: f32 = 0.0005;

/// Strokes and counters from this width on, 0.15 em, can be printed at every size that can be read.
const WIDE: i32 = 15_000;

/// A name in one line of letters, standing on y = 0. All lengths in em.
#[derive(Clone)]
pub(super) struct Line {
    /// The letters, on a grid of [`EM`] steps.
    pub outline: Outline,
    /// Narrowest stroke of all letters.
    pub stroke: f32,
    /// Narrowest counter of all letters.
    pub counter: f32,
    /// Height of a small x.
    pub x_height: f32,
    /// Height of a capital letter.
    pub cap_height: f32,
    /// Its lower left and its upper right corner.
    pub box_around: [Vec2; 2],
}

/// Sets a name in letters.
pub(super) fn set(name: &str, font: Font) -> Result<Line, FigureError> {
    let font = open(font);
    let glyphs = shape(name, &font).map_err(|missing| FigureError::LetterMissing {
        letter: missing.into(),
        other: Font::ALL.into_iter().find(|other| shape(name, &open(*other)).is_ok()),
    })?;
    let scaler = ScalerFont::unhinted(font.clone(), None);
    let em = f32::from(font.units_per_em());
    let (mut contours, mut stroke, mut counter) = (Vec::new(), WIDE, WIDE);
    let mut start = Vec2::ZERO;
    for (glyph, position) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
        let offset = Vec2::new(position.x_offset as f32, position.y_offset as f32);
        let mut pen = Pen { contours: Vec::new(), at: Vec2::ZERO, start: start + offset, em };
        if let Some(outline) = scaler.outline(GlyphId::new(glyph.glyph_id)) {
            outline.draw(DrawMemory::Scratch, &mut pen).expect("the fonts are part of the app");
        }
        let letter = unite(&pen.contours);
        if !letter.is_empty() {
            stroke = narrowest_stroke(&letter, stroke);
            counter = narrowest_counter(&letter, counter);
        }
        contours.extend(letter.into_iter().flatten());
        start += Vec2::new(position.x_advance as f32, position.y_advance as f32);
    }
    let metrics = font.metrics();
    let known = "the fonts are part of the app";
    let outline = unite(&contours);
    let ends =
        |least: fn(Vec2, Vec2) -> Vec2| points(&outline).map(|p| p / EM).reduce(least).unwrap_or_default();
    Ok(Line {
        box_around: [ends(Vec2::min), ends(Vec2::max)],
        outline,
        stroke: stroke as f32 / EM,
        counter: counter as f32 / EM,
        x_height: metrics.x_height.expect(known).to_f64() as f32 / em,
        cap_height: metrics.cap_height.expect(known).to_f64() as f32 / em,
    })
}

/// The typeface in the weight that suits a name.
fn open(font: Font) -> skrifa::Font {
    let (file, weight) = font.file();
    let font = skrifa::Font::new(file, 0).expect("the fonts are part of the app");
    font.instance_builder().variations([("wght", weight)]).build()
}

/// Chooses and places the glyphs, with the joins and the kerning of the typeface. Without one of them, it returns the
/// character that is missing.
fn shape<'a>(name: &'a str, font: &skrifa::Font) -> Result<Buffer, &'a str> {
    let mut glyphs = Buffer::new();
    glyphs.push_str(name);
    glyphs.guess_segment_properties();
    harfrust::shape(&ShaperFont::new(font), &mut glyphs, ShapeOptions::new()).expect("the buffer is new");
    let all = glyphs.glyph_infos();
    let Some(missing) = all.iter().find(|glyph| glyph.glyph_id == 0) else {
        return Ok(glyphs);
    };
    // Accents belong to the character they stand on.
    let start = missing.cluster as usize;
    let end = all.iter().map(|g| g.cluster as usize).filter(|&c| c > start).min().unwrap_or(name.len());
    Err(&name[start..end])
}

/// Draws the outline of a glyph in straight pieces.
struct Pen {
    contours: Vec<Vec<IntPoint>>,
    at: Vec2,
    /// Where the glyph starts, in font units.
    start: Vec2,
    /// Font units per em.
    em: f32,
}

impl Pen {
    fn point(&mut self, at: Vec2) {
        let p = ((self.start + at) * (EM / self.em)).round().as_ivec2();
        self.contours.last_mut().expect("a contour starts with move_to").push(IntPoint::new(p.x, p.y));
        self.at = at;
    }
}

impl PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(Vec::new());
        self.point(Vec2::new(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.point(Vec2::new(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // The same curve with two control points.
        let (from, control, to) = (self.at, Vec2::new(cx, cy), Vec2::new(x, y));
        let (a, b) = (from.lerp(control, 2.0 / 3.0), to.lerp(control, 2.0 / 3.0));
        self.curve_to(a.x, a.y, b.x, b.y, x, y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (from, a, b, to) = (self.at, Vec2::new(ax, ay), Vec2::new(bx, by), Vec2::new(x, y));
        let bend = (from - 2.0 * a + b).length().max((a - 2.0 * b + to).length());
        let pieces = (0.75 * bend / (TOLERANCE * self.em)).sqrt().ceil().max(1.0);
        for i in 1..=pieces as u32 {
            let t = i as f32 / pieces;
            let (p, q, r) = (from.lerp(a, t), a.lerp(b, t), b.lerp(to, t));
            self.point(p.lerp(q, t).lerp(q.lerp(r, t), t));
        }
    }

    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lettering::outline::points;

    /// All Latin letters of the European languages in Unicode's first blocks, with digits and the usual signs.
    fn european() -> String {
        let accented = ('À'..='ž').filter(|c| c.is_alphabetic() && !matches!(c, 'ĸ' | 'ŉ'));
        let signs = "0123456789 .,-–'’\"„“”!?&+/()ȘșȚțẞẀẁẂẃẄẅỲỳ";
        ('A'..='Z').chain('a'..='z').chain(accented).chain(signs.chars()).collect()
    }

    #[test]
    fn typefaces_have_the_letters_of_europe() {
        for font in [Font::Sans, Font::Serif, Font::Round] {
            shape(&european(), &open(font)).unwrap();
        }
        // Dutch writes these as i and j today.
        shape(&european().replace(['Ĳ', 'ĳ'], ""), &open(Font::Script)).unwrap();
    }

    #[test]
    fn a_missing_character_is_named_with_its_accents() {
        for (name, missing) in [("Bella 🐶", "🐶"), ("Mia 👩‍🚀!", "👩‍🚀"), ("龍", "龍")] {
            assert_eq!(shape(name, &open(Font::Sans)).unwrap_err(), missing);
        }
    }

    #[test]
    fn typed_accents_look_like_ready_made_ones() {
        for font in Font::ALL {
            let [ready, typed] = ["Zoë", "Zoe\u{308}"].map(|name| set(name, font).unwrap());
            assert_eq!(ready.outline, typed.outline);
        }
    }

    #[test]
    fn composed_accents_sit_on_their_letter() {
        // Rubik has no ţ of its own, so the cedilla is a glyph with an offset.
        let [plain, accented] = ["t", "ţ"].map(|name| {
            let points: Vec<Vec2> = points(&set(name, Font::Sans).unwrap().outline).collect();
            [Vec2::min, Vec2::max].map(|pick| points.iter().copied().reduce(pick).unwrap() / EM)
        });
        assert!(accented[0].y < plain[0].y - 0.1, "{accented:?}");
        assert!(accented[1].x < plain[1].x + 0.05, "{accented:?}");
    }

    #[test]
    fn strokes_and_counters_are_as_wide_as_the_readme_of_the_fonts_says() {
        for (font, stroke, counter) in [
            (Font::Script, 0.046, 0.065),
            (Font::Sans, 0.072, 0.121),
            (Font::Serif, 0.060, 0.122),
            (Font::Round, 0.057, 0.104),
        ] {
            // Among these are the narrowest places of all four.
            let lines = ["a", "e", "m", "p", "4"].map(|letter| set(letter, font).unwrap());
            let narrowest = |width: fn(&Line) -> f32| lines.iter().map(width).fold(1.0, f32::min);
            assert!((narrowest(|line| line.stroke) - stroke).abs() < 0.001, "{font:?}");
            assert!((narrowest(|line| line.counter) - counter).abs() < 0.001, "{font:?}");
        }
    }

    #[test]
    fn curves_stay_close_to_their_shape() {
        let mut pen = Pen { contours: Vec::new(), at: Vec2::ZERO, start: Vec2::ZERO, em: 1000.0 };
        pen.move_to(1000.0, 0.0);
        // A quarter of a circle.
        pen.curve_to(1000.0, 552.285, 552.285, 1000.0, 0.0, 1000.0);
        let points: Vec<Vec2> =
            pen.contours[0].iter().map(|p| Vec2::new(p.x as f32, p.y as f32) / EM).collect();
        for pair in points.windows(2) {
            let middle = (pair[0] + pair[1]) / 2.0;
            assert!((middle.length() - 1.0).abs() < 1.5 * TOLERANCE, "{middle}");
        }
        assert!(points.len() < 40, "{}", points.len());
    }
}
