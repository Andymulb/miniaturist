//! Gaussian blur, one axis after the other.

use std::iter::{once, repeat_n};

use rayon::prelude::*;

use super::{row_and_layer, upright_planes};
use crate::Grid;

/// Gaussian blur with a radius of 4 sigma, cells beyond the border count as their nearest neighbour inside.
pub fn blur(values: &Grid<f32>, sigma: f32) -> Grid<f32> {
    let weights = weights(sigma);
    let mut blurred = Grid::filled(values.size, values.origin, values.pitch, 0.0);
    let (row, layer) = row_and_layer(values.size);
    blurred.cells.par_chunks_mut(layer).zip(values.cells.par_chunks(layer)).for_each_init(
        || (Vec::new(), Vec::new()),
        |(wide_row, copy), (blurred, values)| {
            copy.resize(values.len(), 0.0);
            for (to, from) in copy.chunks_mut(row).zip(values.chunks(row)) {
                blur_along_row(from, to, &weights, wide_row);
            }
            blur_across_rows(copy, blurred.chunks_mut(row), &weights);
        },
    );
    upright_planes(&mut blurred.cells, values.size).into_par_iter().for_each_init(Vec::new, |copy, rows| {
        copy.clear();
        rows.iter().for_each(|row| copy.extend_from_slice(row));
        blur_across_rows(copy, rows.into_iter(), &weights);
    });
    blurred
}

/// Weights of a cell itself and of the ones 1, 2, ... cells away from it on either side.
fn weights(sigma: f32) -> Vec<f32> {
    let sigma = f64::from(sigma);
    let radius = (4.0 * sigma + 0.5) as u32;
    let sides = (1..=radius).map(|distance| (-0.5 * (f64::from(distance) / sigma).powi(2)).exp());
    let sum = 1.0 + 2.0 * sides.clone().sum::<f64>();
    once(1.0).chain(sides).map(|weight| (weight / sum) as f32).collect()
}

fn blur_along_row(from: &[f32], to: &mut [f32], weights: &[f32], wide_row: &mut Vec<f32>) {
    let radius = weights.len() - 1;
    wide_row.clear();
    wide_row.extend(repeat_n(from[0], radius));
    wide_row.extend_from_slice(from);
    wide_row.extend(repeat_n(from[from.len() - 1], radius));
    weighted_sum(to, weights, |shift| &wide_row[radius.strict_add_signed(shift)..][..from.len()]);
}

fn blur_across_rows<'a>(from: &[f32], to: impl ExactSizeIterator<Item = &'a mut [f32]>, weights: &[f32]) {
    let last = to.len() - 1;
    for (y, row) in to.enumerate() {
        let len = row.len();
        weighted_sum(row, weights, |shift| &from[y.saturating_add_signed(shift).min(last) * len..][..len]);
    }
}

/// Adds up lines of values: the middle one and, for each further weight, the two that are shifted by 1, 2, ... places.
fn weighted_sum<'a>(sum: &mut [f32], weights: &[f32], line: impl Fn(isize) -> &'a [f32]) {
    for (sum, value) in sum.iter_mut().zip(line(0)) {
        *sum = weights[0] * value;
    }
    for (shift, weight) in (1..).zip(&weights[1..]) {
        for ((sum, before), after) in sum.iter_mut().zip(line(-shift)).zip(line(shift)) {
            *sum += weight * (before + after);
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::IVec3;

    use super::*;
    use crate::voxel::testing::noise;

    /// Adds up all cells around a cell, each with its weight from the bell curve.
    fn blurred_value(values: &Grid<f32>, cell: IVec3, sigma: f64) -> f64 {
        let radius = (4.0 * sigma + 0.5) as i32;
        let width = 2 * radius + 1;
        let (mut sum, mut total) = (0.0, 0.0);
        for i in 0..width.pow(3) {
            let step = IVec3::new(i % width, i / width % width, i / width / width) - radius;
            let place = (cell + step).clamp(IVec3::ZERO, values.size.as_ivec3() - 1);
            let weight = (-0.5 * f64::from(step.length_squared()) / (sigma * sigma)).exp();
            sum += weight * f64::from(values.cells[values.index(place.as_uvec3())]);
            total += weight;
        }
        sum / total
    }

    #[test]
    fn weighs_all_cells_around() {
        let values = noise([9, 7, 8], 1);
        for sigma in [0.4, 0.6, 1.5] {
            for (i, &value) in blur(&values, sigma).cells.iter().enumerate() {
                let expected = blurred_value(&values, values.cell(i).as_ivec3(), f64::from(sigma));
                assert!((f64::from(value) - expected).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn changes_nothing_without_a_radius() {
        let values = noise([5, 4, 3], 2);
        assert_eq!(blur(&values, 0.0), values);
        assert!(blur(&noise([0, 4, 3], 2), 1.0).cells.is_empty());
    }
}
