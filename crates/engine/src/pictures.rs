//! Pictures for answers, for the app in the browser, and for approval.

use std::io::Cursor;

use image::{DynamicImage, GrayImage, ImageBuffer, ImageFormat, Luma, Pixel, Rgb, RgbImage, imageops};
use miniaturist_compare::{Difference, Kind, PhotoResult};
use miniaturist_figure::NamePlan;
use miniaturist_geometry::{
    Bounds, Mesh,
    glam::{Vec2, Vec3},
    picture::{self, Camera, Paint, PictureSize},
};

use crate::{
    operations::Place,
    refused::Refused,
    words::{self, Captions},
};

/// Longest side of a picture in pixels. AI services make larger pictures smaller anyway.
const LONGEST: u32 = 1568;

/// Colour of places to look at, and of the figure's outline over a photo.
const RED: [u8; 3] = [214, 60, 40];
/// Colour of the photo's outline over the figure.
const BLUE: [u8; 3] = [30, 90, 220];

/// A direction to look from, in degrees, and what to call it.
#[derive(Clone)]
pub(crate) struct Side {
    pub turn: f32,
    pub tilt: f32,
    pub name: String,
}

impl Side {
    pub fn new(turn: f32, tilt: f32, name: impl Into<String>) -> Self {
        Self { turn, tilt, name: name.into() }
    }

    /// A view from the side.
    pub fn around(turn: f32) -> Self {
        let name = match turn {
            0.0 => ", the viewer's side",
            180.0 => ", the back",
            _ => "",
        };
        Self::new(turn, 0.0, format!("{turn}°{name}"))
    }

    /// The sides that show a figure best. Most figures stand along the x axis. Straight from the side or from the front,
    /// legs, ears and tails would hide each other, and nobody could count them. With more sides, each would be so small
    /// that AI models miss a second tail.
    pub fn four() -> [Self; 4] {
        [-30.0, 30.0, 210.0, 150.0].map(Self::around)
    }

    /// The direction from which a place on the outside is seen best.
    pub fn facing(place: Vec3, figure: Bounds) -> f32 {
        // As if the figure were as wide as it is long. Else the front would look like the best side for most of a flank.
        let outwards = (place - figure.center()) / figure.size().max(Vec3::splat(0.1));
        outwards.x.atan2(-outwards.y).to_degrees().round()
    }
}

/// How to look at a mesh.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub mesh: &'a Mesh,
    /// The box that is shown.
    pub bounds: Bounds,
    /// A place in it to look at more closely.
    pub close_up: Option<Place>,
    pub paint: Paint<'a>,
}

impl<'a> View<'a> {
    /// The whole mesh.
    pub fn of(mesh: &'a Mesh) -> Result<Self, Refused> {
        let bounds = mesh.bounds().ok_or("There is nothing to see: the figure is empty.")?;
        Ok(Self { mesh, bounds, close_up: None, paint: Paint::Clay })
    }

    /// One picture for each direction, all in the same size.
    pub fn from(&self, sides: &[Side]) -> RgbImage {
        let width = width_in_sheet(sides.len());
        sheet(&sides.iter().map(|side| (side.name.clone(), self.square(side, width))).collect::<Vec<_>>())
    }

    /// Two states of a figure from the same directions. `self` is the later one.
    pub fn with_before(&self, before: &Mesh, sides: &[Side]) -> RgbImage {
        let states = [("Before", View { mesh: before, ..*self }), ("After", *self)];
        let pictures = sides.iter().flat_map(|side| {
            states.each_ref().map(|(when, view)| ((*when).to_owned(), view.square(side, width_in_sheet(2))))
        });
        sheet(&pictures.collect::<Vec<_>>())
    }

    /// The mesh with a circle around each of some places, and names as far as there is room. Each is shown once, from its
    /// own side.
    pub fn with_places(&self, places: &[(String, Vec3)]) -> RgbImage {
        let is_on = |side: &Side, at: Vec3| {
            (Side::facing(at, self.bounds) / 90.0).round().rem_euclid(4.0) * 90.0 == side.turn
        };
        let mut sides = [0.0, 90.0, 180.0, 270.0].map(Side::around).to_vec();
        sides.retain(|side| places.iter().any(|(_, at)| is_on(side, *at)));
        let width = width_in_sheet(sides.len());
        let size = PictureSize { width, height: width };
        let marked = sides.into_iter().map(|side| {
            let (camera, mut picture) = (self.camera(&side, size), self.square(&side, width));
            let circles = places.iter().filter(|(_, at)| is_on(&side, *at)).filter_map(|(name, at)| {
                let (middle, distance) = camera.project(*at)?;
                Some(Circle { middle, radius: 2.5 * camera.focal / distance, label: name.clone() })
            });
            let figure = picture::outline(self.mesh, &camera, size);
            mark(&mut [&mut picture], &circles.collect::<Vec<_>>(), &figure);
            (side.name, picture)
        });
        sheet(&marked.collect::<Vec<_>>())
    }

    /// A direction with a name that also says how to read off places in its picture.
    pub fn with_scale(&self, side: Side) -> Side {
        let size = PictureSize { width: 1000, height: 1000 };
        let camera = self.camera(&side, size);
        let middle = self.close_up.map_or(self.bounds.center(), |place| place.at.into());
        let width = camera.project(middle).map_or(0.0, |(_, distance)| 1000.0 * distance / camera.focal);
        let name = format!("{}: {} wide around {}", side.name, words::mm(width), words::place(middle));
        Side { name, ..side }
    }

    fn camera(&self, side: &Side, size: PictureSize) -> Camera {
        let whole = Camera::around(self.bounds, side.turn, side.tilt, size);
        let close_up = self.close_up.and_then(|place| whole.close_up(place.at.into(), place.radius_mm, size));
        close_up.unwrap_or(whole)
    }

    /// One picture. A small circle marks the place of a close-up.
    fn square(&self, side: &Side, width: u32) -> RgbImage {
        let size = PictureSize { width, height: width };
        let mut picture = picture::view(self.mesh, &self.camera(side, size), size, self.paint);
        if self.close_up.is_some() {
            circle(&mut picture, Vec2::splat(width as f32 / 2.0), 6.0, RED);
        }
        picture
    }

    /// The part of the base in front of the person who reads the name on it, large enough to read it letter by letter.
    pub fn name_on_base(&self, base_top: f32, name: &NamePlan) -> RgbImage {
        let of_base: Vec<_> = self.mesh.positions.iter().copied().filter(|p| p.z <= base_top).collect();
        let base = Bounds::of(&of_base).unwrap_or(self.bounds);
        let whole = PictureSize { width: LONGEST, height: LONGEST };
        let mut camera = Camera::around(base, name.turn, 55.0, whole);
        // How far places are behind the middle of the base, for whoever reads the name.
        let away = Vec2::from_angle(name.turn.to_radians()).perp();
        let behind = |place: Vec2| (place - base.center().truncate()).dot(away);
        let nearest = of_base.iter().map(|place| behind(place.truncate())).fold(0.0, f32::min);
        // The name is in front of the feet, but a long one can begin behind the middle of the base. Or somebody has put it
        // there.
        let farthest = name.corners.map(behind).into_iter().fold(-nearest / 2.0, f32::max);
        let at = |behind: f32, z: f32| (base.center().truncate() + away * behind).extend(z);
        let [top, bottom] = [at(farthest, base.max.z + name.relief), at(nearest, base.min.z)]
            .map(|place| camera.project(place).map_or(0.0, |(at, _)| at.y));
        let edge = 0.03 * (bottom - top);
        camera.center.y -= top - edge;
        let height = bottom - top + 2.0 * edge;
        let size = PictureSize { height: (height as u32).clamp(200, LONGEST), ..whole };
        picture::view(self.mesh, &camera, size, self.paint)
    }
}

/// The part of a photo that shows the subject, and the camera for pictures of a figure that cover it.
struct Part {
    photo: RgbImage,
    mask: GrayImage,
    camera: Camera,
    size: PictureSize,
    /// Its upper left corner in the photo.
    corner: Vec2,
    scale: f32,
}

impl Part {
    fn new(photo: &RgbImage, mask: &GrayImage, camera: &Camera) -> Self {
        let [left, top, width, height] = frame(mask);
        let corner = Vec2::new(left as f32, top as f32);
        let scale = width_in_sheet(2) as f32 / width.max(height) as f32;
        let size = PictureSize { width: scaled(width, scale), height: scaled(height, scale) };
        let camera = Camera {
            from_world: camera.from_world,
            focal: camera.focal * scale,
            center: (camera.center - corner) * scale,
        };
        let photo = imageops::crop_imm(photo, left, top, width, height).to_image();
        let photo = imageops::thumbnail(&photo, size.width, size.height);
        let mask = imageops::crop_imm(mask, left, top, width, height).to_image();
        let mask = imageops::thumbnail(&mask, size.width, size.height);
        Self { photo, mask, camera, size, corner, scale }
    }

    /// A circle around a place that differs, with what the figure lacks (−) or the photo doesn't show (+).
    fn circle(&self, place: &Difference) -> Option<Circle> {
        let (_, distance) = self.camera.project(place.on_figure)?;
        let sign = if place.kind == Kind::Missing { '−' } else { '+' };
        let unsure = if place.is_sure { "" } else { "?" };
        Some(Circle {
            middle: (place.in_photo - self.corner) * self.scale,
            radius: self.camera.focal * place.size.max(1.5) / distance,
            label: format!("{sign}{}{unsure}", words::mm(place.size)),
        })
    }
}

/// The subject in a photo, and the figure as the photo's camera sees it, with its whole base. Places that surely differ
/// have a circle in both.
pub(crate) fn same_side(
    photo: &RgbImage,
    mask: &GrayImage,
    result: &PhotoResult,
    figure: &View,
) -> [RgbImage; 2] {
    let part = Part::new(photo, mask, &result.camera);
    let sure = result.differences.iter().filter(|place| place.is_sure);
    let circles: Vec<_> = sure.filter_map(|place| part.circle(place)).collect();
    let Part { mut photo, camera, size, .. } = part;
    let size = Vec2::new(size.width as f32, size.height as f32);
    let (mut low, mut high) = (Vec2::ZERO, size);
    for (at, _) in figure.mesh.positions.iter().filter_map(|&place| camera.project(place)) {
        // A very wide base can come close to the camera.
        (low, high) = (low.min(at - 10.0).max(-size), high.max(at + 10.0).min(2.0 * size));
    }
    let camera = Camera { center: camera.center - low, ..camera };
    let size = PictureSize { width: (high - low).x as u32, height: (high - low).y as u32 };
    let mut seen = picture::view(figure.mesh, &camera, size, figure.paint);
    for Circle { middle, radius, .. } in circles {
        circle(&mut photo, middle, radius, RED);
        circle(&mut seen, middle - low, radius, RED);
    }
    [photo, seen]
}

/// Side by side, seen from where the photo was taken: the photo with the outline of the figure, and the figure with the
/// outline of the photo. Places that differ have a circle in both, with what the figure lacks (−) or the photo doesn't
/// show (+).
pub(crate) fn compared(photo: &RgbImage, mask: &GrayImage, result: &PhotoResult, figure: &Mesh) -> RgbImage {
    let part = Part::new(photo, mask, &result.camera);
    let circles: Vec<_> = result.differences.iter().filter_map(|place| part.circle(place)).collect();
    let Part { mut photo, mask, camera, size, .. } = part;
    trace(&mut photo, &picture::outline(figure, &camera, size), RED);
    let mut clay = picture::view(figure, &camera, size, Paint::Clay);
    trace(&mut clay, &mask, BLUE);
    mark(&mut [&mut photo, &mut clay], &circles, &mask);
    let signs = if circles.is_empty() { "" } else { " (− missing, + not in the photo)" };
    sheet(&[
        ("Photo, outline of the figure in red".into(), photo),
        (format!("Figure, outline of the photo in blue{signs}"), clay),
    ])
}

/// The photo once for each shape, faded outside of it.
pub(crate) fn cut_outs(photo: &RgbImage, masks: &[(String, GrayImage)]) -> RgbImage {
    let (width, height) = photo.dimensions();
    let scale = width_in_sheet(masks.len()) as f32 / width.max(height) as f32;
    let (width, height) = (scaled(width, scale), scaled(height, scale));
    let photo = imageops::thumbnail(photo, width, height);
    let faded = masks.iter().map(|(name, mask)| {
        let mut faded = photo.clone();
        fade(&mut faded, &imageops::thumbnail(mask, width, height), 0.2);
        (name.clone(), faded)
    });
    sheet(&faded.collect::<Vec<_>>())
}

/// Fades everything outside of a shape into white, except for the share `rest` of it.
pub(crate) fn fade(picture: &mut RgbImage, shape: &GrayImage, rest: f32) {
    for (pixel, inside) in picture.pixels_mut().zip(shape.pixels()) {
        let share = rest + (1.0 - rest) * f32::from(inside.0[0]) / 255.0;
        pixel.0 = pixel.0.map(|c| (f32::from(c) * share + 255.0 * (1.0 - share)) as u8);
    }
}

/// What a person approves: some lines of text, the figure from four sides and, left of it, the photo with the figure from
/// the photo's side below. `photos` holds none, one or both of these two, with their names. `views` holds from where the four
/// show it: how far around and from above, in degrees.
pub(crate) fn approval(
    figure: &View,
    views: [(f32, f32); 4],
    photos: &[(&str, RgbImage)],
    captions: &Captions,
) -> RgbImage {
    const SIDE: u32 = 512;
    let from = |(turn, tilt)| figure.square(&Side::new(turn, tilt, ""), SIDE);
    let mut cells: Vec<_> = captions.sides.iter().map(String::as_str).zip(views.map(from)).collect();
    let empty = RgbImage::from_pixel(SIDE, SIDE, *cells[0].1.get_pixel(0, 0));
    if !photos.is_empty() {
        for row in 0..2 {
            let cell = photos.get(row).map(|(name, picture)| (*name, framed(picture, empty.clone())));
            cells.insert(3 * row, cell.unwrap_or(("", empty.clone())));
        }
    }
    let cells: Vec<_> = cells.iter().map(|(name, picture)| (*name, picture)).collect();
    let cells = picture::sheet(&cells, cells.len() as u32 / 2);

    let text = picture::text(&captions.lines, cells.width(), 24);
    let mut whole = RgbImage::new(cells.width(), text.height() + cells.height());
    imageops::replace(&mut whole, &text, 0, 0);
    imageops::replace(&mut whole, &cells, 0, text.height().into());
    limited(whole)
}

/// A picture as large as possible in the middle of an empty square.
fn framed(picture: &RgbImage, mut square: RgbImage) -> RgbImage {
    let side = square.width();
    let scale = side as f32 / picture.width().max(picture.height()) as f32;
    let picture =
        imageops::thumbnail(picture, scaled(picture.width(), scale), scaled(picture.height(), scale));
    let [left, top] =
        [picture.width(), picture.height()].map(|length| (side.saturating_sub(length) / 2).into());
    imageops::replace(&mut square, &picture, left, top);
    square
}

/// How large the app in the browser shows a photo: as it is, or with this longest side.
pub(crate) fn shown_size([width, height]: [u32; 2]) -> [u32; 2] {
    const LONGEST: u32 = 2048;
    let longest = width.max(height);
    if longest <= LONGEST {
        return [width, height];
    }
    [width, height].map(|length| (length as f32 * LONGEST as f32 / longest as f32).round().max(1.0) as u32)
}

/// A photo or its cut-out in the size for the browser.
pub(crate) fn shown<P: Pixel<Subpixel = u8> + 'static>(
    picture: &ImageBuffer<P, Vec<u8>>,
) -> ImageBuffer<P, Vec<u8>> {
    let size = picture.dimensions().into();
    let [width, height] = shown_size(size);
    if size == [width, height] { picture.clone() } else { imageops::thumbnail(picture, width, height) }
}

/// The figure at a glance.
pub(crate) fn small(figure: &View) -> RgbImage {
    figure.square(&Side::new(-30.0, 15.0, ""), 480)
}

/// A picture as the content of a PNG file.
pub(crate) fn png(picture: impl Into<DynamicImage>) -> Result<Vec<u8>, Refused> {
    let mut bytes = Cursor::new(Vec::new());
    let written = picture.into().write_to(&mut bytes, ImageFormat::Png);
    written.map_err(|e| format!("The picture could not be written: {e}."))?;
    Ok(bytes.into_inner())
}

/// Puts pictures of the same size into rows, each below its name.
fn sheet(pictures: &[(String, RgbImage)]) -> RgbImage {
    let pictures: Vec<_> = pictures.iter().map(|(name, picture)| (name.as_str(), picture)).collect();
    limited(picture::sheet(&pictures, columns(pictures.len())))
}

fn columns(pictures: usize) -> u32 {
    match pictures {
        1 => 1,
        2 | 4 => 2,
        _ => 3,
    }
}

/// How wide each of some pictures should be.
fn width_in_sheet(pictures: usize) -> u32 {
    (1536 / columns(pictures)).min(1024)
}

/// Makes a picture smaller if it is too large.
fn limited(picture: RgbImage) -> RgbImage {
    let (width, height) = picture.dimensions();
    let scale = LONGEST as f32 / width.max(height) as f32;
    if scale >= 1.0 {
        picture
    } else {
        imageops::thumbnail(&picture, scaled(width, scale), scaled(height, scale))
    }
}

fn scaled(length: u32, scale: f32) -> u32 {
    ((length as f32 * scale) as u32).max(1)
}

/// The part of a photo to show: the subject with some space around it. Left, top, width and height.
fn frame(mask: &GrayImage) -> [u32; 4] {
    let (width, height) = mask.dimensions();
    let (mut min, mut max) = ([width, height], [0, 0]);
    for (x, y, _) in mask.enumerate_pixels().filter(|(_, _, share)| share.0[0] >= 128) {
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x + 1), max[1].max(y + 1)];
    }
    if min[0] >= max[0] {
        return [0, 0, width, height];
    }
    let space = (max[0] - min[0]).max(max[1] - min[1]) / 6;
    let (left, top) = (min[0].saturating_sub(space), min[1].saturating_sub(space));
    [left, top, (max[0] + space).min(width) - left, (max[1] + space).min(height) - top]
}

/// A place in a picture, in pixels, with its name.
struct Circle {
    middle: Vec2,
    radius: f32,
    label: String,
}

/// Draws circles into pictures of the same view, with their labels beside them. The first labels are the most important:
/// a later one is left out if it would hide another label or a circle. The figure is only hidden if there is no way around.
fn mark(pictures: &mut [&mut RgbImage], circles: &[Circle], figure: &GrayImage) {
    const TAKEN: Luma<u8> = Luma([255]);
    let mut taken = figure.clone();
    taken.pixels_mut().for_each(|share| share.0[0] /= 128);
    for Circle { middle, radius, .. } in circles {
        pictures.iter_mut().for_each(|picture| circle(picture, *middle, *radius, RED));
        let [left, top] = (middle - radius).to_array().map(|at| at as i64);
        let side = (2.0 * radius) as u32;
        imageops::replace(&mut taken, &GrayImage::from_pixel(side, side, TAKEN), left, top);
    }
    for Circle { middle, radius, label } in circles {
        let label = picture::label(label, 16);
        let (width, height) = label.dimensions();
        let size = Vec2::new(width as f32, height as f32);
        let corners = [Vec2::X, Vec2::NEG_X, Vec2::NEG_Y, Vec2::Y]
            .map(|side| (middle + side * (radius + 4.0 + size / 2.0) - size / 2.0).to_array());
        let free =
            corners.into_iter().filter(|corner| corner.iter().all(|at| *at >= 0.0)).filter_map(|corner| {
                let [left, top] = corner.map(|at| at as u32);
                let part = imageops::crop_imm(&taken, left, top, width, height).to_image();
                let is_free =
                    part.dimensions() == (width, height) && !part.pixels().any(|share| *share == TAKEN);
                is_free.then(|| (part.iter().filter(|share| **share > 0).count(), [left.into(), top.into()]))
            });
        if let Some((_, [left, top])) = free.min_by_key(|(hidden, _)| *hidden) {
            pictures.iter_mut().for_each(|picture| imageops::replace(*picture, &label, left, top));
            imageops::replace(&mut taken, &GrayImage::from_pixel(width, height, TAKEN), left, top);
        }
    }
}

/// Draws a circle with a line three pixels wide.
fn circle(picture: &mut RgbImage, middle: Vec2, radius: f32, color: [u8; 3]) {
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let distance = middle.distance(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
        if (distance - radius).abs() < 1.5 {
            *pixel = Rgb(color);
        }
    }
}

/// Draws the rim of a shape as a line two pixels wide.
fn trace(picture: &mut RgbImage, shape: &GrayImage, color: [u8; 3]) {
    let inside = |x: i64, y: i64| {
        let pixel =
            u32::try_from(x).ok().zip(u32::try_from(y).ok()).and_then(|(x, y)| shape.get_pixel_checked(x, y));
        pixel.is_some_and(|share| share.0[0] >= 128)
    };
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let (x, y) = (i64::from(x), i64::from(y));
        let near = [(-2, 0), (2, 0), (0, -2), (0, 2)];
        if inside(x, y) && near.iter().any(|(dx, dy)| !inside(x + dx, y + dy)) {
            *pixel = Rgb(color);
        }
    }
}

#[cfg(test)]
mod tests {
    use miniaturist_compare::Verdict;
    use miniaturist_geometry::glam::{Affine3A, vec2, vec3};

    use super::*;
    use crate::tests::cuboid;

    /// Middle of the pixels of a colour, and how far they are from it at least and at most.
    fn ring<'a>(pixels: impl Iterator<Item = (u32, u32, &'a Rgb<u8>)>, color: [u8; 3]) -> (Vec2, f32, f32) {
        let places: Vec<Vec2> = pixels
            .filter(|(.., pixel)| pixel.0 == color)
            .map(|(x, y, _)| vec2(x as f32 + 0.5, y as f32 + 0.5))
            .collect();
        let middle = places.iter().sum::<Vec2>() / places.len() as f32;
        let distances = || places.iter().map(|place| place.distance(middle));
        (middle, distances().fold(f32::MAX, f32::min), distances().fold(0.0, f32::max))
    }

    #[test]
    fn places_have_a_circle_in_the_view_from_their_side() {
        let figure = cuboid(vec3(-20.0, -10.0, 0.0), vec3(20.0, 10.0, 60.0));
        let view = View::of(&figure).unwrap();
        let places = [("front", vec3(-15.0, -10.0, 45.0)), ("side", vec3(20.0, 7.0, 10.0))];
        let places = places.map(|(name, at)| (name.to_owned(), at));
        let size = PictureSize { width: 1024, height: 1024 };
        for (place, turn) in places.iter().zip([0.0, 90.0]) {
            let picture = view.with_places(std::slice::from_ref(place));
            let (middle, least, most) = ring(picture.enumerate_pixels(), RED);
            let caption = Vec2::Y * (picture.height() - size.height) as f32;
            let (expected, _) = view.camera(&Side::around(turn), size).project(place.1).unwrap();
            assert!(middle.distance(expected + caption) < 1.0, "{middle}, not {expected}");
            assert!(most - least < 4.0 && (20.0..60.0).contains(&least), "{least} to {most}");
        }
        assert_eq!(view.with_places(&places).width(), 1536, "both sides, but no other");
    }

    #[test]
    fn among_many_places_the_first_keep_their_names() {
        let circles = (0..40).map(|i| Circle {
            middle: vec2(250.0 + 14.0 * (i % 8) as f32, 250.0 + 17.0 * (i / 8) as f32),
            radius: 12.0,
            label: format!("thin-part-{i}"),
        });
        let circles: Vec<_> = circles.collect();
        let figure = GrayImage::from_pixel(600, 600, Luma([255]));
        let empty = RgbImage::from_pixel(600, 600, Rgb([90; 3]));
        let (mut picture, mut bare) = (empty.clone(), empty);
        mark(&mut [&mut picture], &circles, &figure);
        circles.iter().for_each(|it| circle(&mut bare, it.middle, it.radius, RED));
        let red = |picture: &RgbImage| picture.pixels().filter(|pixel| pixel.0 == RED).count();
        assert_eq!(red(&picture), red(&bare), "every circle is seen whole");
        let label = picture::label("thin-part-0", 16);
        let corner = (250 - 12 - 4 - label.width(), 250 - label.height() / 2);
        let shown =
            imageops::crop_imm(&picture, corner.0, corner.1, label.width(), label.height()).to_image();
        assert!(shown == label, "the first name is seen whole");
    }

    /// An AI often makes a leg or a tail too many. Only somebody who looks can find it.
    #[test]
    fn every_leg_can_be_counted() {
        let mut figure = cuboid(vec3(-25.0, -9.0, 30.0), vec3(25.0, 9.0, 50.0));
        for (x, y) in [(-20.0, -6.0), (20.0, -6.0), (-20.0, 6.0), (20.0, 6.0)] {
            figure.append(&cuboid(vec3(x - 1.5, y - 1.5, 0.0), vec3(x + 1.5, y + 1.5, 30.0)));
        }
        let view = View::of(&figure).unwrap();
        let size = PictureSize { width: 512, height: 512 };
        for side in Side::four() {
            let camera = view.camera(&side, size);
            let shape = picture::outline(&figure, &camera, size);
            let knees = camera.project(vec3(0.0, 0.0, 15.0)).unwrap().0.y as u32;
            let row: Vec<bool> = (0..size.width).map(|x| shape.get_pixel(x, knees).0[0] > 127).collect();
            let legs = row.windows(2).filter(|pair| !pair[0] && pair[1]).count();
            assert_eq!(legs, 4, "{}", side.name);
        }
    }

    #[test]
    fn a_caption_tells_how_wide_its_picture_is() {
        let figure = cuboid(vec3(-20.0, -10.0, 0.0), vec3(20.0, 10.0, 60.0));
        let mut view = View::of(&figure).unwrap();
        let name = |view: &View, turn| view.with_scale(Side::around(turn)).name;
        assert_eq!(name(&view, 90.0), "90°: 75.3 mm wide around [0, 0, 30]");
        let size = PictureSize { width: 1000, height: 1000 };
        let border = view.camera(&Side::around(90.0), size).project(vec3(0.0, 75.3 / 2.0, 30.0)).unwrap().0;
        assert!((border.x - 1000.0).abs() < 1.0, "{border}");
        view.close_up = Some(Place { at: [20.0, 0.0, 50.0], radius_mm: 4.7 });
        assert_eq!(name(&view, 0.0), "0°, the viewer's side: 10 mm wide around [20, 0, 50]");
        let close_up = view.from(&[Side::around(90.0)]);
        let (middle, _, most) = ring(close_up.enumerate_pixels(), RED);
        assert!((middle.x - 512.0).abs() < 1.0 && most < 8.0, "{middle}, {most}");
    }

    #[test]
    fn a_long_name_is_shown_whole() {
        // It reaches behind the middle of the base, or somebody has put it at the back. Whoever reads it stands in front, on
        // the right or anywhere else.
        for (back, turn) in [(-2.0, 0.0), (3.5, 0.0), (-2.0, 90.0), (-2.0, -140.0)] {
            let corners =
                [[-25.0, back - 1.0], [25.0, back - 1.0], [25.0, back], [-25.0, back]].map(Vec2::from);
            let around = Affine3A::from_rotation_z(f32::to_radians(turn));
            let name = NamePlan {
                letter: 1.0,
                smallest: 1.0,
                length: 50.0,
                relief: 0.8,
                turn,
                at: Vec2::ZERO,
                corners: corners.map(|corner| around.transform_point3(corner.extend(0.0)).truncate()),
                over: 0.0,
                is_covered: false,
            };
            let mut base = cuboid(vec3(-30.0, -12.0, 0.0), vec3(30.0, 4.0, 4.0));
            let mut named = base.clone();
            named.append(&cuboid(corners[0].extend(4.0), corners[2].extend(4.8)));
            base.transform(around);
            named.transform(around);
            let [plain, named] = [&base, &named].map(|mesh| View::of(mesh).unwrap().name_on_base(4.0, &name));
            assert_eq!(plain.dimensions(), named.dimensions());
            let differs = plain.pixels().zip(named.pixels()).map(|(a, b)| a != b).collect::<Vec<_>>();
            let rows: Vec<_> = (0..)
                .zip(differs.chunks(plain.width() as usize))
                .filter(|(_, row)| row.contains(&true))
                .collect();
            assert!(rows.len() > 20 && rows[0].0 > 5, "{turn}: {} rows from {} on", rows.len(), rows[0].0);
        }
    }

    #[test]
    fn what_differs_has_a_circle_at_the_same_place_in_both() {
        // The photo shows a square 40 mm wide. The figure lacks 10 mm of it on the left.
        let photo = RgbImage::from_pixel(300, 300, Rgb([90, 120, 60]));
        let mask = GrayImage::from_fn(300, 300, |x, y| {
            Luma([if (50..250).contains(&x) && (50..250).contains(&y) { 255 } else { 0 }])
        });
        let square = Bounds { min: vec3(-20.0, 0.0, -20.0), max: vec3(20.0, 0.0, 20.0) };
        let mut camera = Camera::around(square, 0.0, 0.0, PictureSize { width: 300, height: 300 });
        let (corner, _) = camera.project(square.min).unwrap();
        camera.focal *= 100.0 / (150.0 - corner.x);
        let figure = cuboid(vec3(-10.0, -0.1, -20.0), vec3(20.0, 0.1, 20.0));
        let lacks = Difference {
            kind: Kind::Missing,
            size: 10.0,
            in_photo: vec2(75.0, 150.0),
            on_figure: vec3(-10.0, 0.0, 0.0),
            is_sure: true,
        };
        let result = PhotoResult { verdict: Verdict::Differs, camera, differences: vec![lacks], error: 0.5 };
        let picture = compared(&photo, &mask, &result, &figure);
        let half = picture.width() / 2;
        let colored = |is_right: bool, color: [u8; 3]| {
            let pixels = picture.enumerate_pixels();
            pixels.filter(move |(x, _, pixel)| (*x >= half) == is_right && pixel.0 == color)
        };
        let (middle, least, most) = ring(colored(true, RED), RED);
        // The square with a sixth more on each side fills 768 pixels.
        let scale = 768.0 / (200.0 * 4.0 / 3.0);
        let expected = vec2(half as f32, (picture.height() - 768) as f32)
            + (lacks.in_photo - (50.0 - 200.0 / 6.0)) * scale;
        assert!(
            middle.distance(expected) < 2.0 && most - least < 4.0,
            "{middle}, not {expected}: {least} to {most}"
        );
        let part = Part::new(&photo, &mask, &camera);
        let label = |kind, is_sure| part.circle(&Difference { kind, is_sure, ..lacks }).unwrap().label;
        assert_eq!(label(Kind::Missing, true), "−10 mm");
        assert_eq!(label(Kind::Extra, false), "+10 mm?");
        // The outline of the figure in the photo, and that of the photo around the figure.
        let left = |color| colored(false, color).map(|(x, ..)| x).filter(|x| *x > 600).max();
        assert!(left(RED).is_some() && colored(false, BLUE).next().is_none());
        assert!(colored(true, BLUE).count() > 1000);
    }

    #[test]
    fn shows_the_whole_base_from_the_side_of_the_photo() {
        let photo = RgbImage::from_pixel(300, 300, Rgb([90, 120, 60]));
        let mask = GrayImage::from_fn(300, 300, |x, y| {
            Luma([if (50..250).contains(&x) && (50..250).contains(&y) { 255 } else { 0 }])
        });
        // It shows a figure 40 mm wide and high as large as possible, so the wider base hangs out of the photo.
        let bounds = Bounds { min: vec3(-20.0, -1.0, -20.0), max: vec3(20.0, 1.0, 20.0) };
        let camera = Camera::around(bounds, 0.0, 0.0, PictureSize { width: 300, height: 300 });
        let corners = |[left, right]: [f32; 2], [low, high]: [f32; 2]| {
            [vec3(left, 0.0, low), vec3(right, 0.0, low), vec3(right, 0.0, high), vec3(left, 0.0, high)]
        };
        let places = [corners([-20.0, 20.0], [-20.0, 20.0]), corners([-50.0, 25.0], [-30.0, -20.0])].concat();
        let figure = Mesh::new(places, vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]]);
        let result = PhotoResult { verdict: Verdict::Matches, camera, differences: vec![], error: 0.5 };
        let [_, shown] = same_side(&photo, &mask, &result, &View::of(&figure).unwrap());
        let (width, height) = shown.dimensions();
        let background = *shown.get_pixel(0, 0);
        let is_rim = |x, y| x == 0 || y == 0 || x + 1 == width || y + 1 == height;
        assert!(shown.enumerate_pixels().all(|(x, y, pixel)| !is_rim(x, y) || *pixel == background));
        // Its base is 75 mm wide.
        let row = |y: u32| (0..width).filter(|&x| *shown.get_pixel(x, y) != background).count();
        let (base, figure) = (row(height - 30), row(height / 2));
        assert!((base as f32 / figure as f32 - 75.0 / 40.0).abs() < 0.05, "{base} and {figure} pixels");
    }

    #[test]
    fn shows_photos_for_approval_as_large_as_the_views() {
        let figure = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::Z], vec![[0, 1, 2]]);
        let figure = View::of(&figure).unwrap();
        let lines = vec!["Luna".into(), "70 mm high".into()];
        let captions = Captions { lines, photo: "", same_side: "", sides: Default::default() };
        let colors = [[250, 0, 0], [0, 250, 0]];
        for (width, height) in [(300, 200), (200, 300), (100, 400)] {
            let photos = colors.map(|color| ("photo", RgbImage::from_pixel(width, height, Rgb(color))));
            for photos in [&photos[..], &photos[..1], &[]] {
                let whole = approval(&figure, [(0.0, 20.0); 4], photos, &captions);
                assert_eq!(whole.width(), if photos.is_empty() { 1024 } else { 1536 });
                for (i, color) in colors.into_iter().enumerate() {
                    let shown = whole.pixels().filter(|pixel| pixel.0 == color).count() as f32;
                    let longer = width.max(height) as f32;
                    let full = 512.0 * 512.0 * width.min(height) as f32 / longer;
                    let expected = if i < photos.len() { full } else { 0.0 };
                    assert!((shown - expected).abs() <= 0.02 * full, "{width} x {height}: {shown}");
                }
            }
        }
    }
}
