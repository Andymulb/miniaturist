//! What print services for full colour take: a ZIP file with the shape (OBJ), a picture with its colours (PNG) and the note
//! that the two belong together (MTL).

use std::io::{self, BufWriter, Cursor, Seek, Write};

use glam::{Vec3, vec3};
use image::{ImageFormat, RgbImage};
use rayon::prelude::*;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use zip::{CompressionMethod, DateTime, ZipWriter, write::SimpleFileOptions};

use crate::Mesh;

/// Width and height of the picture in pixels. No service that tells its limit takes less.
const SIDE: u32 = 2048;
/// The picture is divided into squares for two triangles each. With fewer pixels, their colours would run into each other.
const LEAST_SQUARE: u32 = 6;
/// Neighbouring triangles fill blocks of so many squares along each side.
const BLOCK: u32 = 8;

/// Writes a ZIP file with the mesh in millimetres and its colours in a picture. `color` gives the sRGB colour at a place on a
/// triangle, `name` becomes that of the files inside, as far as every program can read it.
///
/// Up to 225,000 triangles, the picture has 2048 x 2048 pixels.
pub fn write_zip(
    mesh: &Mesh,
    color: impl Fn(usize, Vec3) -> [u8; 3] + Sync,
    name: &str,
    out: impl Write + Seek,
) -> io::Result<()> {
    let name = plain(name);
    let sheet = Sheet::new(mesh, &color);
    let mut archive = ZipWriter::new(out);
    // Without the time of writing, the same figure always gives the same file.
    let options =
        SimpleFileOptions::default().last_modified_time(DateTime::default()).compression_level(Some(3));

    archive.start_file(format!("{name}.obj"), options)?;
    write_obj(mesh, &sheet, &name, BufWriter::new(&mut archive))?;
    archive.start_file(format!("{name}.mtl"), options)?;
    writeln!(archive, "newmtl figure\nKa 1 1 1\nKd 1 1 1\nKs 0 0 0\nillum 1\nmap_Kd {name}.png")?;
    let mut picture = Cursor::new(Vec::new());
    let written = sheet.picture(mesh, color).write_to(&mut picture, ImageFormat::Png);
    written.map_err(io::Error::other)?;
    // It is compressed already.
    let as_it_is = options.compression_method(CompressionMethod::Stored).compression_level(None);
    archive.start_file(format!("{name}.png"), as_it_is)?;
    archive.write_all(&picture.into_inner())?;
    archive.finish()?;
    Ok(())
}

/// A name of letters, digits and dashes that no program stumbles over.
fn plain(name: &str) -> String {
    let fits = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    // Accents come apart from their letters and go.
    let name: String = name.nfd().filter(|&c| !is_combining_mark(c)).map(fits).collect();
    let name: Vec<_> = name.split('-').filter(|part| !part.is_empty()).collect();
    if name.is_empty() { "figure".into() } else { name.join("-") }
}

fn write_obj(mesh: &Mesh, sheet: &Sheet, name: &str, mut out: impl Write) -> io::Result<()> {
    writeln!(out, "# Lengths in millimetres, Z up\nmtllib {name}.mtl\no figure\nusemtl figure")?;
    for Vec3 { x, y, z } in &mesh.positions {
        writeln!(out, "v {x} {y} {z}")?;
    }
    for triangle in 0..mesh.triangles.len() {
        for [x, y] in sheet.corners(triangle) {
            // From the middle of a pixel, counted from the lower edge.
            let [x, y] = [x, sheet.side - 1 - y].map(|at| (f64::from(at) + 0.5) / f64::from(sheet.side));
            writeln!(out, "vt {x:.6} {y:.6}")?;
        }
    }
    for (triangle, corners) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = corners.map(|point| point + 1);
        let first = 3 * triangle + 1;
        writeln!(out, "f {a}/{first} {b}/{} {c}/{}", first + 1, first + 2)?;
    }
    out.flush()
}

/// How the triangles are spread over the picture: two in each square, one from its upper left corner, the other from its
/// lower right one. The corners lie in the middle of pixels.
///
/// What is close on the figure is mostly close in the picture as well. Programs that shrink the picture for a quick look mix
/// the colours of neighbours, and on the figure nobody should see specks from somewhere else.
struct Sheet {
    /// Pixels in a row.
    side: u32,
    /// Squares in a row.
    count: u32,
    /// Pixels along a square.
    square: u32,
    /// The triangles in the order of their places, two for each square.
    triangles: Vec<u32>,
    /// The place of each triangle.
    places: Vec<u32>,
}

impl Sheet {
    fn new(mesh: &Mesh, color: impl Fn(usize, Vec3) -> [u8; 3] + Sync) -> Self {
        let triangles = in_order(mesh, color);
        let mut places = vec![0; triangles.len()];
        for (place, &triangle) in triangles.iter().enumerate() {
            places[triangle as usize] = place as u32;
        }
        let (side, count) = Self::size(triangles.len());
        Self { side, count, square: side / count, triangles, places }
    }

    /// Pixels and squares in a row.
    fn size(triangles: usize) -> (u32, u32) {
        let count = (triangles.div_ceil(2) as f64).sqrt().ceil().max(1.0) as u32;
        let count = count.next_multiple_of(BLOCK);
        (SIDE.max(count * LEAST_SQUARE), count)
    }

    /// Pixels along the two sides of a triangle. Between it and the other one in its square, enough stay free that their
    /// colours don't mix when a program looks between the pixels.
    fn leg(&self) -> u32 {
        self.square - 3
    }

    /// The square of a triangle by its upper left pixel, and whether it lies in the lower right corner.
    fn place(&self, triangle: usize) -> ([u32; 2], bool) {
        let place = self.places[triangle];
        let (block, within) = (place / 2 / BLOCK.pow(2), place / 2 % BLOCK.pow(2));
        let in_a_row = self.count / BLOCK;
        let [column, row] = [block % in_a_row, block / in_a_row];
        let square = [column * BLOCK + every_second_bit(within), row * BLOCK + every_second_bit(within >> 1)];
        (square.map(|at| at * self.square), place % 2 == 1)
    }

    /// The triangle in a square. Where the picture stays free, it is one from nearby, or its edges would get dark. None only
    /// without any triangles.
    fn triangle(&self, [x, y]: [u32; 2], is_second: bool) -> Option<usize> {
        let x = x.min(self.count - 1);
        let within = with_gaps(x % BLOCK) | with_gaps(y % BLOCK) << 1;
        let square = (y / BLOCK * (self.count / BLOCK) + x / BLOCK) * BLOCK.pow(2) + within;
        let place = 2 * square as usize + usize::from(is_second);
        self.triangles.get(place).or(self.triangles.last()).map(|&triangle| triangle as usize)
    }

    /// The pixels of the corners of a triangle, from the upper left corner of the picture.
    fn corners(&self, triangle: usize) -> [[u32; 2]; 3] {
        let (at, is_second) = self.place(triangle);
        [[0, 0], [self.leg(), 0], [0, self.leg()]].map(|corner| {
            std::array::from_fn(|k| at[k] + if is_second { self.square - 1 - corner[k] } else { corner[k] })
        })
    }

    fn picture(&self, mesh: &Mesh, color: impl Fn(usize, Vec3) -> [u8; 3] + Sync) -> RgbImage {
        let (side, square) = (self.side, self.square);
        let mut picture = RgbImage::new(side, side);
        picture.par_chunks_mut(3 * side as usize).enumerate().for_each(|(y, row)| {
            for (x, pixel) in row.as_chunks_mut().0.iter_mut().enumerate() {
                let [x, y] = [x as u32, y as u32];
                let at = [x / square, y / square];
                let [x, y] = [x % square, y % square];
                // Beyond the diagonal lies the other triangle.
                let is_second = x + y >= square;
                let Some(triangle) = self.triangle(at, is_second) else { continue };
                let [x, y] = if is_second { [square - 1 - x, square - 1 - y] } else { [x, y] };
                let [a, b, c] = mesh.corners(mesh.triangles[triangle]);
                let along = vec3(x as f32, y as f32, 0.0) / self.leg() as f32;
                *pixel = color(triangle, a + (b - a) * along.x + (c - a) * along.y);
            }
        });
        picture
    }
}

/// The triangles in the order in which a curve through small cubes meets them, each cube close to the one before. Those in a
/// single colour come last, colour by colour: a base has long thin triangles, which show every other colour beside them.
fn in_order(mesh: &Mesh, color: impl Fn(usize, Vec3) -> [u8; 3] + Sync) -> Vec<u32> {
    let middle = |corners: &[u32; 3]| mesh.corners(*corners).iter().sum::<Vec3>() / 3.0;
    let least = mesh.positions.iter().copied().reduce(Vec3::min).unwrap_or_default();
    let most = mesh.positions.iter().copied().reduce(Vec3::max).unwrap_or_default();
    // Each cube has a number of ten bits along each axis.
    let scale = 1023.0 / (most - least).max_element().max(f32::MIN_POSITIVE);
    let cube = |corners| {
        let at = ((middle(corners) - least) * scale).to_array().map(|it| it as u32);
        (0..10).fold(0u32, |code, bit| {
            (0..3).fold(code, |code, k| code | (at[k] >> bit & 1) << (3 * bit + k as u32))
        })
    };
    let single = |triangle: usize| {
        let [a, b, c] = mesh.corners(mesh.triangles[triangle]).map(|at| color(triangle, at));
        (a == b && b == c).then_some(a)
    };
    let mut order: Vec<_> = (0..mesh.triangles.len())
        .into_par_iter()
        .map(|i| (single(i), cube(&mesh.triangles[i]), i as u32))
        .collect();
    order.par_sort_unstable();
    order.into_iter().map(|(.., triangle)| triangle).collect()
}

/// The bits of a small number with a free one before each.
fn with_gaps(number: u32) -> u32 {
    (0..BLOCK.ilog2()).fold(0, |all, bit| all | (number >> bit & 1) << (2 * bit))
}

/// The lowest bit of a number and every second one after it.
fn every_second_bit(number: u32) -> u32 {
    (0..BLOCK.ilog2()).fold(0, |all, bit| all | (number >> (2 * bit) & 1) << bit)
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, io::Read};

    use glam::{Vec2, vec2};
    use zip::ZipArchive;

    use super::*;
    use crate::{
        files::{Format, read},
        solid::hull,
    };

    /// The files in a ZIP with their names.
    fn files_in(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let file = |index| {
            let (mut file, mut bytes) = (archive.by_index(index).unwrap(), Vec::new());
            file.read_to_end(&mut bytes).unwrap();
            (file.name().unwrap().into_owned(), bytes)
        };
        (0..3).map(file).collect()
    }

    /// The colour that a program shows there: a mixture of the four nearest pixels.
    fn between_pixels(picture: &RgbImage, at: Vec2) -> [f32; 3] {
        let at = vec2(at.x, 1.0 - at.y) * picture.width() as f32 - 0.5;
        let (corner, part) = (at.floor(), at.fract());
        let pixel = |x: f32, y: f32| picture.get_pixel((corner.x + x) as u32, (corner.y + y) as u32).0;
        std::array::from_fn(|k| {
            let [a, b, c, d] = [pixel(0.0, 0.0), pixel(1.0, 0.0), pixel(0.0, 1.0), pixel(1.0, 1.0)]
                .map(|it| f32::from(it[k]));
            (a + (b - a) * part.x) * (1.0 - part.y) + (c + (d - c) * part.x) * part.y
        })
    }

    fn ball(points: u32) -> Mesh {
        let point = |i: u32| {
            let (z, turn) = (1.0 - (2 * i + 1) as f32 / points as f32, i as f32 * 2.399_963);
            vec3(turn.cos() * (1.0 - z * z).sqrt(), turn.sin() * (1.0 - z * z).sqrt(), z) * 20.0
        };
        hull(&(0..points).map(point).collect::<Vec<_>>()).unwrap()
    }

    /// A slow change of colour with a sharp border, which no triangle crosses.
    fn color_at(is_upper: bool, at: Vec3) -> [u8; 3] {
        let [x, y] = [at.x, at.y].map(|it| (128.0 + 5.0 * it).round() as u8);
        [x, y, if is_upper { 250 } else { 5 }]
    }

    #[test]
    fn shape_and_colours_come_back() {
        for points in [12, 30_000] {
            let mesh = ball(points);
            let middle = |triangle: usize| mesh.corners(mesh.triangles[triangle]).iter().sum::<Vec3>() / 3.0;
            let color = |triangle, at| color_at(middle(triangle).z > 0.0, at);
            let write = || {
                let mut bytes = Cursor::new(Vec::new());
                write_zip(&mesh, color, "Lüna / Rex 2", &mut bytes).unwrap();
                bytes.into_inner()
            };
            let bytes = write();
            assert!(bytes == write(), "the same figure gives the same file");
            let files = files_in(&bytes);
            let [obj, mtl, png] = ["obj", "mtl", "png"].map(|kind| &files[&format!("Luna-Rex-2.{kind}")]);
            assert!(str::from_utf8(mtl).unwrap().contains("map_Kd Luna-Rex-2.png\n"));

            let read = read(obj, Format::Obj).unwrap();
            assert!(read.surface().is_closed() && read.body_labels().1 == 1);
            assert_eq!((read.triangles.len(), read.volume()), (mesh.triangles.len(), mesh.volume()));

            let picture = image::load_from_memory(png).unwrap().into_rgb8();
            assert_eq!(picture.dimensions(), (2048, 2048));
            let text = str::from_utf8(obj).unwrap();
            assert!(text.contains("mtllib Luna-Rex-2.mtl\n"));
            let number = |word: &str| word.parse::<f32>().unwrap();
            let places: Vec<Vec2> = (text.lines().filter_map(|line| line.strip_prefix("vt ")))
                .map(|line| line.split_once(' ').map(|(x, y)| vec2(number(x), number(y))).unwrap())
                .collect();
            let faces = text.lines().filter_map(|line| line.strip_prefix("f "));
            for (triangle, line) in faces.enumerate() {
                let at = line
                    .split(' ')
                    .map(|word| places[word.split_once('/').unwrap().1.parse::<usize>().unwrap() - 1]);
                let at: Vec<Vec2> = at.collect();
                for share in [vec3(1.0, 1.0, 1.0) / 3.0, vec3(0.05, 0.05, 0.9), vec3(0.02, 0.49, 0.49)] {
                    let shown = between_pixels(&picture, at[0] * share.x + at[1] * share.y + at[2] * share.z);
                    let corners = mesh.corners(mesh.triangles[triangle]);
                    let place = corners[0] * share.x + corners[1] * share.y + corners[2] * share.z;
                    let expected = color(triangle, place).map(f32::from);
                    let off = (0..3).map(|k| (shown[k] - expected[k]).abs()).fold(0.0, f32::max);
                    assert!(off <= 2.0, "{shown:?} instead of {expected:?} on {triangle} of {points}");
                }
            }
        }
    }

    #[test]
    fn many_triangles_get_a_larger_picture() {
        let square = |triangles| {
            let (side, count) = Sheet::size(triangles);
            assert!(2 * (count as usize).pow(2) >= triangles);
            (side, side / count)
        };
        assert_eq!([0, 200_000, 225_000].map(square), [(2048, 256), (2048, 6), (2048, 6)]);
        let (side, pixels) = square(1_000_000);
        assert!(side > 4000 && pixels == 6);
    }

    #[test]
    fn neighbours_stay_together() {
        let mesh = ball(30_000);
        let sheet = Sheet::new(&mesh, |_, at| color_at(true, at));
        let middle = |triangle: usize| mesh.corners(mesh.triangles[triangle]).iter().sum::<Vec3>() / 3.0;
        let (mut near, mut all) = (0, 0);
        for (x, y) in (0..sheet.count).flat_map(|x| (1..sheet.count).map(move |y| (x, y))) {
            if let [Some(a), Some(b)] = [[x, y - 1], [x, y]].map(|square| sheet.triangle(square, false)) {
                all += 1;
                near += usize::from(middle(a).distance(middle(b)) < 4.0);
            }
        }
        assert!(all > 25_000 && near > all * 4 / 5, "{near} of {all}");
    }

    #[test]
    fn names_are_plain() {
        assert_eq!([plain("Luna"), plain("../a b"), plain("ß")], ["Luna", "a-b", "figure"]);
    }
}
