//! From a cut-out photo to the pixels that a network wants, with the same rounding as the originals.
//!
//! The resize repeats Pillow's filters for 8-bit pictures (own code after Pillow's `Resample.c`, MIT-CMU):
//! first all rows, then all columns, weights as whole numbers with 22 bits after the point. The order of the steps
//! follows `image.h` of trellis2-metal (Apache-2.0, Copyright 2026 Suvaditya Mukherjee).

use image::{Rgb, RgbImage, Rgba, RgbaImage};
use rayon::prelude::*;

use crate::{Error, Result};

const LONGEST: u32 = 1024;

/// How a network wants its pixels.
pub struct Look {
    pub filter: Filter,
    /// The middle of its values for red, green and blue, and how far they spread.
    pub mean: [f32; 3],
    pub spread: [f32; 3],
}

/// Which old pixels count how much for a new one.
#[derive(Clone, Copy)]
pub enum Filter {
    Lanczos,
    Bicubic,
}

/// Square cut-out with the subject from edge to edge, at most 1024 pixels wide.
pub fn subject(cut_out: &RgbaImage) -> Result<RgbaImage> {
    let (w, h) = cut_out.dimensions();
    let scale = (LONGEST as f64 / w.max(h) as f64).min(1.);
    let shrunk;
    let small = if scale < 1. {
        shrunk = shrink_rgba(cut_out, ((w as f64 * scale) as u32).max(1), ((h as f64 * scale) as u32).max(1));
        &shrunk
    } else {
        cut_out
    };
    // box around everything that is at least 80 % opaque
    let mut bounds: Option<[u32; 4]> = None;
    for (x, y, _) in small.enumerate_pixels().filter(|p| p.2[3] > 204) {
        let b = bounds.get_or_insert([x, y, x, y]);
        *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    let [left, top, right, bottom] = bounds.ok_or(Error::Empty)?;
    let half = ((right - left).max(bottom - top) / 2) as f64;
    if half < 1. {
        return Err(Error::Empty);
    }
    if cut_out.pixels().all(|p| p[3] == 255) {
        return Err(Error::NotCutOut);
    }
    let start = |a: u32, b: u32| ((a + b) as f64 / 2. - half).round_ties_even() as i64;
    let end = |a: u32, b: u32| ((a + b) as f64 / 2. + half).round_ties_even() as i64;
    let (x0, y0) = (start(left, right), start(top, bottom));
    let (w, h) = (end(left, right) - x0, end(top, bottom) - y0);
    Ok(RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let (x, y) = (x as i64 + x0, y as i64 + y0);
        if x < 0 || y < 0 || x >= small.width() as i64 || y >= small.height() as i64 {
            return Rgba([0; 4]); // outside the photo
        }
        *small.get_pixel(x as u32, y as u32)
    }))
}

/// The cut-out in front of an even grey from 0, black, to 255, white.
pub fn on(cut_out: &RgbaImage, grey: u8) -> RgbImage {
    let grey = grey as f32 / 255.;
    RgbImage::from_fn(cut_out.width(), cut_out.height(), |x, y| {
        let p = cut_out.get_pixel(x, y);
        let alpha = p[3] as f32 / 255.;
        Rgb([0, 1, 2].map(|c| ((p[c] as f32 / 255. * alpha + grey * (1. - alpha)) * 255.) as u8))
    })
}

/// Resized to `size` x `size`, normalised, as [3, size, size]: first all reds, row by row.
pub fn pixels(picture: &RgbImage, size: u32, look: &Look) -> Vec<f32> {
    let Look { filter, mean, spread } = look;
    let small = resize::<3>(picture.as_raw(), picture.dimensions(), (size, size), *filter);
    (0..3)
        .flat_map(|c| small.iter().skip(c).step_by(3).map(move |v| (*v as f32 / 255. - mean[c]) / spread[c]))
        .collect()
}

/// Colours count as much as they are visible, so that hidden ones don't bleed into the edge.
fn shrink_rgba(picture: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let mut raw = picture.as_raw().clone();
    raw.par_chunks_exact_mut(4).for_each(|p| {
        for c in 0..3 {
            let v = p[c] as u32 * p[3] as u32 + 128;
            p[c] = (((v >> 8) + v) >> 8) as u8;
        }
    });
    let mut raw = resize::<4>(&raw, picture.dimensions(), (w, h), Filter::Lanczos);
    for p in raw.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] != 0 && p[3] != 255) {
        for c in 0..3 {
            p[c] = (255 * p[c] as u32 / p[3] as u32).min(255) as u8;
        }
    }
    RgbaImage::from_fn(w, h, |x, y| {
        let i = (y * w + x) as usize * 4;
        Rgba([raw[i], raw[i + 1], raw[i + 2], raw[i + 3]])
    })
}

/// For each new pixel: the first old one that counts, and the weights from there on.
fn weights(old: u32, new: u32, filter: Filter) -> Vec<(usize, Vec<i32>)> {
    let sinc =
        |x: f64| if x == 0. { 1. } else { (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI) };
    let lanczos = |x: f64| if (-3. ..3.).contains(&x) { sinc(x) * sinc(x / 3.) } else { 0. };
    let bicubic = |x: f64| match x.abs() {
        x if x < 1. => (1.5 * x - 2.5) * x * x + 1.,
        x if x < 2. => (((x - 5.) * x + 8.) * x - 4.) * -0.5,
        _ => 0.,
    };
    let (count, reach): (&dyn Fn(f64) -> f64, f64) = match filter {
        Filter::Lanczos => (&lanczos, 3.),
        Filter::Bicubic => (&bicubic, 2.),
    };
    let scale = old as f64 / new as f64;
    let wide = scale.max(1.);
    let reach = reach * wide;
    (0..new)
        .map(|i| {
            let centre = (i as f64 + 0.5) * scale;
            let first = ((centre - reach + 0.5) as i64).max(0);
            let last = ((centre + reach + 0.5) as i64).min(old as i64);
            let raw: Vec<f64> =
                (first..last).map(|k| count((k as f64 - centre + 0.5) * (1. / wide))).collect();
            let sum: f64 = raw.iter().sum();
            let whole = |w: &f64| {
                let w = w / sum * (1 << 22) as f64;
                (if w < 0. { w - 0.5 } else { w + 0.5 }) as i32
            };
            (first as usize, raw.iter().map(whole).collect())
        })
        .collect()
}

fn resize<const C: usize>(
    raw: &[u8],
    (w, h): (u32, u32),
    (new_w, new_h): (u32, u32),
    filter: Filter,
) -> Vec<u8> {
    let round = |sum: i32| (sum >> 22).clamp(0, 255) as u8;
    let (row, new_row) = (w as usize * C, new_w as usize * C);
    let columns = weights(w, new_w, filter);
    let mut wide = vec![0; new_row * h as usize];
    wide.par_chunks_exact_mut(new_row).zip(raw.par_chunks_exact(row)).for_each(|(to, from)| {
        for (p, (first, weights)) in to.as_chunks_mut::<C>().0.iter_mut().zip(&columns) {
            for (c, v) in p.iter_mut().enumerate() {
                let old = from[first * C + c..].iter().step_by(C);
                *v = round(weights.iter().zip(old).fold(1 << 21, |sum, (w, v)| sum + w * *v as i32));
            }
        }
    });
    if h == new_h {
        return wide;
    }
    let rows = weights(h, new_h, filter);
    let mut out = vec![0; new_row * new_h as usize];
    out.par_chunks_exact_mut(new_row).zip(&rows).for_each(|(to, (first, weights))| {
        for (x, v) in to.iter_mut().enumerate() {
            let old = wide[first * new_row + x..].iter().step_by(new_row);
            *v = round(weights.iter().zip(old).fold(1 << 21, |sum, (w, v)| sum + w * *v as i32));
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_colour_stays_even() {
        let grey = RgbImage::from_pixel(37, 21, Rgb([90, 120, 200]));
        for filter in [Filter::Lanczos, Filter::Bicubic] {
            let small = resize::<3>(grey.as_raw(), grey.dimensions(), (16, 40), filter);
            assert!(small.as_chunks::<3>().0.iter().all(|p| *p == [90, 120, 200]));
        }
    }

    #[test]
    fn subject_is_cropped_and_put_on_a_ground() {
        let mut photo = RgbaImage::from_pixel(100, 60, Rgba([255, 0, 0, 0]));
        for (x, y) in (20..41).flat_map(|x| (10..31).map(move |y| (x, y))) {
            photo.put_pixel(x, y, Rgba([10, 20, 30, 255]));
        }
        photo.put_pixel(30, 20, Rgba([0; 4]));
        let subject = subject(&photo).unwrap();
        assert_eq!(subject.dimensions(), (20, 20));
        for grey in [0, 128] {
            let ready = on(&subject, grey);
            assert_eq!(ready.get_pixel(5, 5), &Rgb([10, 20, 30]));
            assert_eq!(ready.get_pixel(10, 10), &Rgb([grey; 3]));
        }
        for (w, h) in [(0, 0), (8, 8), (5000, 1)] {
            assert!(matches!(super::subject(&RgbaImage::new(w, h)), Err(Error::Empty)));
        }
    }

    #[test]
    fn a_photo_without_an_outline_is_refused() {
        let mut photo = RgbaImage::from_pixel(40, 30, Rgba([90, 120, 200, 255]));
        assert!(matches!(subject(&photo), Err(Error::NotCutOut)));
        photo.put_pixel(0, 0, Rgba([0; 4]));
        assert!(subject(&photo).is_ok());
    }
}
