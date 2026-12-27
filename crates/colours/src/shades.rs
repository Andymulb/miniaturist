//! The main shades of a figure, and which of them each point of its surface has.

use std::{array::from_fn, collections::BTreeMap};

use miniaturist_geometry::glam::Vec3;
use rayon::prelude::*;

use crate::{difference::difference, net::Net};

/// So many main shades.
const SHADES: usize = 8;
/// Shades closer than this in CIELAB count as one when the main ones are looked for.
const CELL: f32 = 4.0;
/// How far a point looks around in mm, so that borders become smooth.
const AROUND: f32 = 0.4;
/// How much a point trusts its own colour against what is around it.
const TRUST: f32 = 0.8;
/// A shade more different than this from the own colour is as wrong as any other.
const WRONG: f32 = 30.0;
const MOST_ROUNDS: usize = 14;

/// The number of a main shade for each point.
pub(crate) fn split(net: &Net, colours: &[[f32; 3]]) -> Vec<u8> {
    let shades = main(net, colours);
    let wrong = |colour: &[f32; 3]| -> [f32; SHADES] {
        let far = shades.map(|shade| difference(Vec3::from(*colour), shade));
        let least = far.into_iter().fold(f32::MAX, f32::min);
        far.map(|far| ((far - least) / WRONG).min(1.0))
    };
    let wrong: Vec<_> = colours.par_iter().map(wrong).collect();
    let best = |worth: [f32; SHADES]| {
        let better = |best: usize, other: usize| if worth[other] > worth[best] { other } else { best };
        (0..SHADES).reduce(better).unwrap_or(0) as u8
    };
    let mut numbers: Vec<u8> = wrong.par_iter().map(|wrong| best(wrong.map(|it| -it))).collect();
    for _ in 0..MOST_ROUNDS {
        let around = net.spread(&shares(&numbers), AROUND);
        let next = |(around, wrong): (&[f32; SHADES], &[f32; SHADES])| {
            best(from_fn(|k| around[k] - TRUST * wrong[k]))
        };
        let next: Vec<u8> = around.par_iter().zip(&wrong).map(next).collect();
        let changed = next.iter().zip(&numbers).filter(|(new, old)| new != old).count();
        numbers = next;
        if changed * 5000 < numbers.len() {
            break;
        }
    }
    numbers
}

/// All of the number that a point has, and nothing of the others.
pub(crate) fn shares<const N: usize>(numbers: &[u8]) -> Vec<[f32; N]> {
    numbers.par_iter().map(|&number| from_fn(|k| if k == usize::from(number) { 1.0 } else { 0.0 })).collect()
}

/// The main shades: k-means, starting each time from the shade that is worst off.
fn main(net: &Net, colours: &[[f32; 3]]) -> [Vec3; SHADES] {
    let mut cells = BTreeMap::<[i32; 3], (Vec3, f32)>::new();
    for (i, &colour) in colours.iter().enumerate().filter(|(i, _)| net.has(*i)) {
        let cell = cells.entry(colour.map(|it| (it / CELL).round() as i32)).or_default();
        cell.0 += Vec3::from(colour) * net.area(i);
        cell.1 += net.area(i);
    }
    let tones: Vec<(Vec3, f32)> = cells.into_values().map(|(sum, area)| (sum / area, area)).collect();
    let mean = |tones: &mut dyn Iterator<Item = &(Vec3, f32)>| {
        let (sum, area) =
            tones.fold((Vec3::ZERO, 0.0), |(sum, all), &(tone, area)| (sum + tone * area, all + area));
        (area > 0.0).then(|| sum / area)
    };
    let mut shades = vec![mean(&mut tones.iter()).unwrap_or_default()];
    let nearest = |shades: &[Vec3], tone: Vec3| {
        let far = shades.iter().map(|shade| shade.distance_squared(tone)).enumerate();
        far.reduce(|best, other| if other.1 < best.1 { other } else { best }).unwrap_or_default()
    };
    while shades.len() < SHADES {
        let off = |&(tone, area): &(Vec3, f32)| area * nearest(&shades, tone).1;
        let worst = tones.iter().max_by(|a, b| off(a).total_cmp(&off(b)));
        shades.push(worst.map_or(shades[0], |it| it.0));
        for _ in 0..40 {
            let of: Vec<usize> = tones.iter().map(|&(tone, _)| nearest(&shades, tone).0).collect();
            for (number, shade) in shades.iter_mut().enumerate() {
                let own = tones.iter().zip(&of).filter(|(_, of)| **of == number).map(|(tone, _)| tone);
                *shade = mean(&mut own.into_iter()).unwrap_or(*shade);
            }
        }
    }
    from_fn(|k| shades[k])
}
