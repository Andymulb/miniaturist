use ab_glyph_rasterizer::{Point, Rasterizer, point};
use image::{Rgb, RgbImage, imageops};
use skrifa::{DrawMemory, Font, PathSink, ScalerFont};
use unicode_normalization::UnicodeNormalization;

use super::view::BACKGROUND;

const FONT: &[u8] = include_bytes!("../../../../assets/fonts/rubik/Rubik[wght].ttf");
/// Grey value of the captions.
const INK: u8 = 40;

/// Puts pictures of the same size side by side, each with a caption above it.
pub fn sheet(pictures: &[(&str, &RgbImage)], columns: u32) -> RgbImage {
    let count = pictures.len() as u32;
    let columns = columns.clamp(1, count.max(1));
    let width = pictures.iter().map(|(_, picture)| picture.width()).max().unwrap_or(0);
    let height = pictures.iter().map(|(_, picture)| picture.height()).max().unwrap_or(0);
    let text_height = (width / 24).max(14);
    let row_height = 2 * text_height + height;
    let mut sheet =
        RgbImage::from_pixel(columns * width, count.div_ceil(columns) * row_height, Rgb(BACKGROUND));
    for (i, (caption, picture)) in (0..).zip(pictures) {
        let (left, top) = (i % columns * width, i / columns * row_height);
        let strip = strip(caption, text_height, Some(width));
        imageops::replace(&mut sheet, &strip, left.into(), top.into());
        imageops::replace(&mut sheet, *picture, left.into(), (top + 2 * text_height).into());
    }
    sheet
}

/// Lines of text below each other on a strip of a given width. Lines that are too long go on in the next one, which then
/// stands closer.
pub fn text(lines: &[String], width: u32, height: u32) -> RgbImage {
    let (mut fitting, mut top) = (Vec::new(), 0);
    for line in lines {
        let mut part = String::new();
        for word in line.split(' ') {
            let longer = if part.is_empty() { word.into() } else { format!("{part} {word}") };
            if !part.is_empty() && label(&longer, height).width() > width {
                fitting.push((top, std::mem::replace(&mut part, word.into())));
                top += height * 3 / 2;
            } else {
                part = longer;
            }
        }
        fitting.push((top, part));
        top += 2 * height;
    }
    let mut text = RgbImage::from_pixel(width, top, Rgb(BACKGROUND));
    for (top, line) in fitting {
        // The strips may overlap, but their letters don't.
        for (x, y, dot) in strip(&line, height, Some(width)).enumerate_pixels() {
            let below = text.get_pixel_mut(x, top + y);
            *below = std::cmp::min_by_key(*below, *dot, |pixel| pixel.0);
        }
    }
    text
}

/// A few words on a strip as long as they are and twice as high.
pub fn label(text: &str, height: u32) -> RgbImage {
    strip(text, height, None)
}

/// A strip with a line of text, twice as high as the text. If it has to be shorter than the text, the letters get
/// smaller.
fn strip(text: &str, height: u32, width: Option<u32>) -> RgbImage {
    let font = Font::new(FONT, 0).expect("the font is part of the program");
    let font = font.instance_builder().variations([("wght", 400.0)]).build();
    // An accent can be a character of its own, often so in names of files. It would end up beside its letter.
    let glyphs: Vec<_> =
        text.nfc().map(|letter| font.charmap().map_unicode(letter).unwrap_or_default()).collect();
    let (metrics, em) = (font.glyph_metrics(), f32::from(font.units_per_em()));
    let length = glyphs.iter().map(|glyph| metrics.h_advance(*glyph)).sum::<f32>() / em;
    let (margin, size) = (height as f32 / 2.0, 0.85 * height as f32);
    let width = width.unwrap_or((size * length + 2.0 * margin).ceil() as u32);
    let mut strip = RgbImage::from_pixel(width, 2 * height, Rgb(BACKGROUND));
    let size = size.min((width as f32 - 2.0 * margin) / length);
    if size <= 0.0 {
        return strip;
    }
    let scaler = ScalerFont::unhinted(font.clone(), Some(size));
    let start = point(margin, 1.4 * height as f32);
    let mut pen =
        Pen { ink: Rasterizer::new(width as usize, 2 * height as usize), start, first: start, last: start };
    for glyph in glyphs {
        if let Some(outline) = scaler.outline(glyph) {
            outline.draw(DrawMemory::Scratch, &mut pen).expect("the font is part of the program");
        }
        pen.start.x += metrics.h_advance(glyph) * size / em;
    }
    pen.ink.for_each_pixel_2d(|x, y, cover| {
        let pixel = strip.get_pixel_mut(x, y);
        pixel.0 = pixel.0.map(|c| (f32::from(c) + (f32::from(INK) - f32::from(c)) * cover.min(1.0)) as u8);
    });
    strip
}

/// Draws the outlines of glyphs. In a typeface Y points up, in a picture down.
struct Pen {
    ink: Rasterizer,
    /// Where the glyph stands.
    start: Point,
    first: Point,
    last: Point,
}

impl Pen {
    fn place(&self, x: f32, y: f32) -> Point {
        point(self.start.x + x, self.start.y - y)
    }
}

impl PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.first = self.place(x, y);
        self.last = self.first;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.place(x, y);
        self.ink.draw_line(self.last, to);
        self.last = to;
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let to = self.place(x, y);
        self.ink.draw_quad(self.last, self.place(cx, cy), to);
        self.last = to;
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let to = self.place(x, y);
        self.ink.draw_cubic(self.last, self.place(ax, ay), self.place(bx, by), to);
        self.last = to;
    }

    fn close(&mut self) {
        self.ink.draw_line(self.last, self.first);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: u32 = 120;
    const HEIGHT: u32 = 40;
    /// Height of the strip for the caption.
    const STRIP: u32 = 28;

    fn picture(color: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(WIDTH, HEIGHT, Rgb(color))
    }

    /// First row with ink in the caption of a picture in the first row, or `None` without ink.
    fn first_ink(sheet: &RgbImage, column: u32) -> Option<u32> {
        let ink = |x, y| sheet.get_pixel(x, y).0[0] < 150;
        (0..STRIP).find(|&y| (0..WIDTH).any(|x| ink(column * WIDTH + x, y)))
    }

    #[test]
    fn pictures_stand_below_their_captions() {
        let pictures = [picture([255, 0, 0]), picture([0, 255, 0]), picture([0, 0, 255])];
        let captioned = [("Front", &pictures[0]), ("Side", &pictures[1]), ("Back", &pictures[2])];
        let sheet = sheet(&captioned, 2);
        assert_eq!(sheet.dimensions(), (2 * WIDTH, 2 * (STRIP + HEIGHT)));
        for (i, picture) in (0..).zip(&pictures) {
            let (left, top) = (i % 2 * WIDTH, i / 2 * (STRIP + HEIGHT) + STRIP);
            assert!(*picture == imageops::crop_imm(&sheet, left, top, WIDTH, HEIGHT).to_image());
        }
        assert!(first_ink(&sheet, 0).is_some() && first_ink(&sheet, 1).is_some());
    }

    #[test]
    fn umlauts_have_their_dots() {
        let picture = picture([0; 3]);
        let top = |caption| first_ink(&sheet(&[(caption, &picture)], 1), 0).unwrap();
        for [plain, dotted] in [["A", "Ä"], ["O", "Ö"], ["U", "Ü"], ["a", "ä"], ["o", "ö"], ["u", "ü"]]
        {
            assert!(top(dotted) < top(plain), "{dotted}");
        }
        assert_eq!(top("ß"), top("b"));
    }

    #[test]
    fn shows_names_from_many_countries() {
        let picture = picture([0; 3]);
        let caption = |text: &str| sheet(&[(text, &picture)], 1);
        let unknown = caption("\u{e000}");
        for letter in ["ẞ", "Ł", "İ", "ő", "ō", "ŷ", "Ж"] {
            assert!(caption(letter) != unknown, "{letter}");
        }
        assert!(caption("Zoe\u{308}") == caption("Zoë"));
    }

    #[test]
    fn long_captions_stay_above_their_picture() {
        let picture = picture([0; 3]);
        let sheet = sheet(&[("Much longer than the picture is wide", &picture), ("", &picture)], 2);
        assert!(first_ink(&sheet, 0).is_some());
        assert_eq!(first_ink(&sheet, 1), None);
    }

    #[test]
    fn lines_of_text_stand_below_each_other() {
        let lines = ["Luna", "Much longer than the strip is wide", "Luna"].map(String::from);
        let text = text(&lines, WIDTH, 14);
        assert_eq!(text.dimensions(), (WIDTH, 3 * STRIP + 21));
        let expected = [
            (0, "Luna"),
            (STRIP, "Much longer than"),
            (STRIP + 21, "the strip is wide"),
            (2 * STRIP + 21, "Luna"),
        ];
        // The space above the letters may hold the lower end of a "g" from the line before.
        let below_space =
            |picture: &RgbImage, top| imageops::crop_imm(picture, 0, top + 7, WIDTH, STRIP - 7).to_image();
        for (top, line) in expected {
            assert!(below_space(&text, top) == below_space(&strip(line, 14, Some(WIDTH)), 0), "{line}");
        }
    }

    #[test]
    fn labels_are_as_long_as_their_words() {
        let ink =
            |label: &RgbImage| label.enumerate_pixels().filter(|(.., p)| p.0[0] < 150).map(|(x, ..)| x).max();
        let (short, long) = (label("+3.5 mm", 18), label("+3.5 mm, +3.5 mm", 18));
        assert!(short.height() == 36 && long.height() == 36 && 2 * short.width() < long.width() + 20);
        for label in [short, long] {
            assert!((5..=12).contains(&(label.width() - ink(&label).unwrap())));
        }
    }

    #[test]
    fn takes_any_number_of_columns_and_pictures() {
        assert_eq!(sheet(&[], 3).dimensions(), (0, 0));
        let picture = picture([0; 3]);
        for columns in [0, 1, 7] {
            assert_eq!(sheet(&[("", &picture)], columns).dimensions(), (WIDTH, STRIP + HEIGHT));
        }
        for width in 0..30 {
            sheet(&[("Tiny", &RgbImage::new(width, 1))], 1);
        }
    }
}
