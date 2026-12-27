//! The subject of a photo, brought to a handy size.

use std::{borrow::Cow, cmp::Reverse};

use glam::{UVec2, Vec2};
use image::GrayImage;
use miniaturist_geometry::picture::PictureSize;
use rayon::prelude::*;

use crate::{
    outline::{Outline, Rim},
    regions::regions,
};

/// Length of the subject's longer side in the large picture, in pixels.
const LONGER_SIDE: u32 = 720;
/// Free space around the subject in the large picture, in pixels.
const MARGIN: u32 = 99;
/// The sides of the large picture are a multiple of this, so that they can be divided evenly.
const EVEN: u32 = 9;
/// Side of a square as a share of the subject's longer side. Smaller pieces of a cut-out are specks: about as small as
/// the errors of the measurement.
const SPECK: f32 = 1.0 / 75.0;
/// The app's cut-out is the mean of up to four looks at the photo. Where the share is larger than this, at least one of
/// them has seen the subject, and where it is that much below 1, at least one hasn't.
pub const DOUBT: f32 = 0.2;

/// The part of a photo around its subject. All subjects have the same size here, so distances in pixels mean the same
/// for every photo.
#[derive(Clone)]
pub struct Look {
    /// Share of each pixel that the subject covers; NaN outside of the photo.
    pub cover: Vec<f32>,
    pub outline: Outline,
    /// Pixels of this picture per pixel of the photo.
    pub scale: f32,
    /// Upper left corner of this picture in the photo, in pixels of the photo.
    pub origin: Vec2,
    /// Corners of the box around the subject.
    pub low: Vec2,
    pub high: Vec2,
    /// Corners of the photo.
    pub photo: (Vec2, Vec2),
}

impl Look {
    /// The large picture. `None` if the mask shows no subject, or nothing else.
    pub fn new(mask: &GrayImage) -> Option<Self> {
        let (mut low, mut high) = subject_box(mask)?;
        let (frame, cover) = loop {
            let frame = Frame::around(low, high);
            let mut cover = frame.cover(mask);
            // Strays may have made the box too large, and the subject too small in this picture.
            let rest = wipe_strays(&mut cover, frame.size);
            let Some([rest_low, rest_high]) = rest.map(|corners| corners.map(|at| frame.in_photo(at))) else {
                break (frame, cover);
            };
            let too_large = (rest_low - low).max(high - rest_high).max_element();
            if too_large < 0.05 * (high - low).max_element() {
                break (frame, cover);
            }
            (low, high) = (rest_low, rest_high);
        };
        let here = |at: Vec2| (at - frame.origin) * frame.scale;
        Some(Self {
            outline: Outline::of(&cover, frame.size),
            cover,
            scale: frame.scale,
            origin: frame.origin,
            low: here(low),
            high: here(high),
            photo: (here(Vec2::ZERO), here(Vec2::new(mask.width() as f32, mask.height() as f32))),
        })
    }

    /// The same picture, larger if need be, so that a box fits into it as far as the photo goes. `None` if the box is
    /// several times as large as the subject.
    pub fn with_room_for(&self, low: Vec2, high: Vec2) -> Option<Cow<'_, Self>> {
        let old = self.outline.size;
        let end = Vec2::new(old.width as f32, old.height as f32);
        let before = (-low).min(-self.photo.0).max(Vec2::ZERO);
        let after = (high - end).min(self.photo.1 - end).max(Vec2::ZERO);
        let most = before.max(after).max_element();
        if most == 0.0 {
            return Some(Cow::Borrowed(self));
        }
        if most > 2.0 * LONGER_SIDE as f32 {
            return None;
        }
        // One more pixel, so that a line can be drawn around everything.
        let [before, after] = [before, after].map(|space| space.as_uvec2() + 2);
        let size =
            PictureSize { width: before.x + old.width + after.x, height: before.y + old.height + after.y };
        let moved = |at: Vec2| at + before.as_vec2();
        let photo = (moved(self.photo.0), moved(self.photo.1));
        let cover: Vec<f32> = (0..size.width * size.height)
            .map(|i| {
                let at = UVec2::new(i % size.width, i / size.width);
                let inside = at.wrapping_sub(before);
                let middle = at.as_vec2() + 0.5;
                if inside.x < old.width && inside.y < old.height {
                    self.cover[(inside.y * old.width + inside.x) as usize]
                } else if middle.cmpge(photo.0).all() && middle.cmple(photo.1).all() {
                    // The old picture holds the whole subject.
                    0.0
                } else {
                    f32::NAN
                }
            })
            .collect();
        Some(Cow::Owned(Self {
            outline: Outline::of(&cover, size),
            cover,
            scale: self.scale,
            origin: self.origin - before.as_vec2() / self.scale,
            low: moved(self.low),
            high: moved(self.high),
            photo,
        }))
    }

    /// The same picture as if the photo didn't show these pixels.
    pub fn without(&self, pixels: &[usize]) -> Self {
        let mut cover = self.cover.clone();
        pixels.iter().for_each(|&i| cover[i] = f32::NAN);
        Self { outline: Outline::of(&cover, self.outline.size), cover, ..*self }
    }

    /// The same picture with sides divided by a divisor of [`EVEN`].
    pub fn smaller(&self, by: u32) -> Self {
        let full = self.outline.size;
        let size = PictureSize { width: full.width / by, height: full.height / by };
        let cover: Vec<f32> = (0..size.width * size.height)
            .map(|i| {
                let (x, y) = (i % size.width * by, i / size.width * by);
                average((0..by * by).map(|j| self.cover[((y + j / by) * full.width + x + j % by) as usize]))
            })
            .collect();
        let shrink = 1.0 / by as f32;
        Self {
            outline: Outline::of(&cover, size),
            cover,
            scale: self.scale * shrink,
            origin: self.origin,
            low: self.low * shrink,
            high: self.high * shrink,
            photo: (self.photo.0 * shrink, self.photo.1 * shrink),
        }
    }

    /// Length of the subject's longer side in pixels.
    pub fn side(&self) -> f32 {
        (self.high - self.low).max_element()
    }

    /// True if a place on an outline lies in the photo, not beyond its border.
    pub fn shows(&self, rim: &Rim) -> bool {
        !self.cover[rim.pixel as usize].is_nan()
    }

    /// Distance to the border of the photo in pixels.
    pub fn to_border(&self, at: Vec2) -> f32 {
        (at - self.photo.0).min(self.photo.1 - at).min_element()
    }
}

/// Which part of the photo the large picture shows.
struct Frame {
    size: PictureSize,
    /// Pixels of the picture per pixel of the photo.
    scale: f32,
    /// Upper left corner in pixels of the photo.
    origin: Vec2,
}

impl Frame {
    /// The part around a box, given in pixels of the photo.
    fn around(low: Vec2, high: Vec2) -> Self {
        let scale = LONGER_SIDE as f32 / (high - low).max_element();
        let size = ((high - low) * scale).as_uvec2() + 2 * MARGIN;
        let size =
            PictureSize { width: size.x.next_multiple_of(EVEN), height: size.y.next_multiple_of(EVEN) };
        Self { size, scale, origin: low - MARGIN as f32 / scale }
    }

    fn in_photo(&self, at: Vec2) -> Vec2 {
        self.origin + at / self.scale
    }

    /// Share of each pixel that the subject covers; NaN outside of the photo.
    fn cover(&self, mask: &GrayImage) -> Vec<f32> {
        // About one sample per pixel of the photo, but at least one per pixel of this picture.
        let samples = (1.0 / self.scale).ceil().max(1.0) as usize;
        let step = 1.0 / (self.scale * samples as f32);
        let mut cover = vec![0.0; self.size.width as usize * self.size.height as usize];
        cover.par_chunks_mut(self.size.width as usize).enumerate().for_each(|(y, row)| {
            for (x, cover) in row.iter_mut().enumerate() {
                let corner = self.in_photo(Vec2::new(x as f32, y as f32));
                *cover = average((0..samples * samples).map(|i| {
                    sample(
                        mask,
                        corner + (Vec2::new((i % samples) as f32, (i / samples) as f32) + 0.5) * step,
                    )
                }));
            }
        });
        cover
    }
}

/// Takes away what doesn't belong to the subject, and returns the corners of the box around the rest, `None` if there is
/// nothing. These are specks, and all pieces that lie farther from the largest one than they are long. A bit of the
/// background would look as if the figure lacked something that reaches all the way there.
fn wipe_strays(cover: &mut [f32], size: PictureSize) -> Option<[Vec2; 2]> {
    let width = size.width as usize;
    let may_belong: Vec<_> = cover.iter().map(|&share| (share > DOUBT).then_some(())).collect();
    let mut pieces = regions(width, &may_belong);
    pieces.sort_by_key(|piece| Reverse(piece.len()));
    let corner = |i: usize| Vec2::new((i % width) as f32, (i / width) as f32);
    let around = |pixels: &mut dyn Iterator<Item = usize>| {
        pixels
            .map(|i| [corner(i), corner(i) + 1.0])
            .reduce(|[low, high], [first, last]| [low.min(first), high.max(last)])
    };
    let sure = |piece: &Vec<usize>| around(&mut piece.iter().copied().filter(|&i| cover[i] >= 0.5));
    let largest = pieces.first()?;
    let [low, high] = sure(largest)?;
    let speck = (SPECK * (high - low).max_element()).powi(2);
    let mut alone = vec![0.0; cover.len()];
    largest.iter().for_each(|&i| alone[i] = cover[i]);
    let alone = Outline::of(&alone, size);
    let is_stray = |piece: &Vec<usize>| {
        let far = |&i: &usize| alone.nearest(corner(i)).map(|rim| corner(i).distance(alone.rims[rim].at));
        let near = piece.iter().filter_map(far).fold(f32::INFINITY, f32::min);
        let long = around(&mut piece.iter().copied()).map_or(0.0, |[low, high]| (high - low).max_element());
        piece.len() as f32 <= speck || near > long
    };
    let strays: Vec<usize> = pieces[1..].iter().filter(|piece| is_stray(piece)).flatten().copied().collect();
    strays.iter().for_each(|&i| cover[i] = 0.0);
    around(&mut (0..cover.len()).filter(|&i| cover[i] >= 0.5))
}

/// Average of the known values, NaN if fewer than half are known.
fn average(values: impl Iterator<Item = f32>) -> f32 {
    let (mut sum, mut known, mut all) = (0.0, 0, 0);
    for value in values {
        all += 1;
        if !value.is_nan() {
            known += 1;
            sum += value;
        }
    }
    if known * 2 < all { f32::NAN } else { sum / known as f32 }
}

/// Smallest box around all pixels that belong to the subject. `None` if there are none, or no others.
fn subject_box(mask: &GrayImage) -> Option<(Vec2, Vec2)> {
    let (low, high, count) = mask
        .par_chunks(mask.width().max(1) as usize)
        .enumerate()
        .filter_map(|(y, row)| {
            let first = row.iter().position(|&v| v >= 128)?;
            let last = row.iter().rposition(|&v| v >= 128)?;
            let count = row.iter().filter(|&&v| v >= 128).count();
            Some((UVec2::new(first as u32, y as u32), UVec2::new(last as u32 + 1, y as u32 + 1), count))
        })
        .reduce_with(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2 + b.2))?;
    (count < mask.len()).then_some((low.as_vec2(), high.as_vec2()))
}

/// Value of the mask between the middles of its pixels, from 0 to 1. NaN outside of the photo.
fn sample(mask: &GrayImage, at: Vec2) -> f32 {
    let size = Vec2::new(mask.width() as f32, mask.height() as f32);
    if at.cmplt(Vec2::ZERO).any() || at.cmpgt(size).any() {
        return f32::NAN;
    }
    let place = (at - 0.5).clamp(Vec2::ZERO, size - 1.0);
    let (first, share) = (place.as_uvec2(), place.fract());
    let last = (first + 1).min(UVec2::new(mask.width(), mask.height()) - 1);
    let value = |x, y| f32::from(mask.get_pixel(x, y).0[0]) / 255.0;
    let above = value(first.x, first.y) * (1.0 - share.x) + value(last.x, first.y) * share.x;
    let below = value(first.x, last.y) * (1.0 - share.x) + value(last.x, last.y) * share.x;
    above * (1.0 - share.y) + below * share.y
}
