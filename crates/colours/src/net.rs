use std::collections::HashSet;

use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

/// The surface of a mesh as a net of points, over which something can spread like heat.
#[derive(Debug)]
pub(crate) struct Net {
    /// The part of the surface that belongs to each point, in mm².
    areas: Vec<f32>,
    /// The links of point `i` are `links[start[i]..start[i + 1]]`.
    start: Vec<usize>,
    /// The point at the other end, and how easily something gets there.
    links: Vec<(u32, f32)>,
    /// How easily something leaves each point, all its links together.
    sums: Vec<f32>,
}

impl Net {
    /// `is_in` says which triangles count.
    pub fn new(mesh: &Mesh, is_in: impl Fn(usize) -> bool) -> Self {
        let mut areas = vec![0.0; mesh.positions.len()];
        let mut both_ways = Vec::with_capacity(6 * mesh.triangles.len());
        let triangles = mesh.triangles.iter().enumerate().filter(|(index, _)| is_in(*index));
        for (_, &triangle) in triangles {
            let at = mesh.corners(triangle);
            let double_area = (at[1] - at[0]).cross(at[2] - at[0]).length();
            for (a, b, c) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
                areas[triangle[a] as usize] += double_area / 6.0;
                // The usual weight for heat on a surface: half the cotangent of the angle opposite of the side. Slivers would
                // give huge or negative ones.
                let cotangent =
                    if double_area > 1e-9 { (at[a] - at[c]).dot(at[b] - at[c]) / double_area } else { 0.0 };
                let weight = (cotangent / 2.0).clamp(0.02, 5.0);
                both_ways.push((triangle[a], triangle[b], weight));
                both_ways.push((triangle[b], triangle[a], weight));
            }
        }
        both_ways.par_sort_unstable_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)).then(x.2.total_cmp(&y.2)));
        let mut start = vec![0; areas.len() + 1];
        let mut links = Vec::with_capacity(both_ways.len() / 2);
        for link in both_ways.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
            start[link[0].0 as usize + 1] += 1;
            links.push((link[0].1, link.iter().map(|it| it.2).sum()));
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let sums =
            start.windows(2).map(|ends| links[ends[0]..ends[1]].iter().map(|link| link.1).sum()).collect();
        Self { areas, start, links, sums }
    }

    /// Whether some triangle that counts has this point.
    pub fn has(&self, point: usize) -> bool {
        self.areas[point] > 0.0
    }

    /// The part of the surface that belongs to a point, in mm².
    pub fn area(&self, point: usize) -> f32 {
        self.areas[point]
    }

    /// The points beside a point, and how easily something gets there.
    pub fn around(&self, point: usize) -> &[(u32, f32)] {
        &self.links[self.start[point]..self.start[point + 1]]
    }

    /// The points around one of them, no farther than `reach` mm on the way over the surface, with the straight distance to it.
    /// The other side of a thin ear isn't among them. `places` are those of all points.
    pub fn within(&self, places: &[Vec3], middle: usize, reach: f32) -> Vec<(usize, f32)> {
        let mut seen = HashSet::from([middle]);
        let mut points = vec![(middle, 0.0)];
        let mut next = 0;
        while let Some(&(point, _)) = points.get(next) {
            next += 1;
            for &(other, _) in self.around(point) {
                let other = other as usize;
                let far = places[other].distance(places[middle]);
                if far <= reach && seen.insert(other) {
                    points.push((other, far));
                }
            }
        }
        points
    }

    /// What some values become when they spread over the surface by about `reach` mm: one step of heat in time.
    pub fn spread<const N: usize>(&self, values: &[[f32; N]], reach: f32) -> Vec<[f32; N]> {
        const MOST_STEPS: usize = 60;
        let time = reach * reach / 2.0;
        let own: Vec<f32> = self.areas.iter().map(|area| area.max(1e-9)).collect();
        let right: Vec<_> = values.iter().zip(&own).map(|(value, own)| value.map(|it| own * it)).collect();
        self.solve(&own, time, &right, values, MOST_STEPS)
    }

    /// Solves (own + time · net) · result = right by conjugate gradients, starting from `first`.
    pub fn solve<const N: usize>(
        &self,
        own: &[f32],
        time: f32,
        right: &[[f32; N]],
        first: &[[f32; N]],
        most_steps: usize,
    ) -> Vec<[f32; N]> {
        const EXACT_ENOUGH: f64 = 1e-6;
        /// Below this, the rest is only what gets lost in rounding.
        const ROUNDING: f64 = 1e-12;
        let apply = |values: &[[f32; N]]| -> Vec<[f32; N]> {
            let at = |i: usize| {
                let own = own[i] + time * self.sums[i];
                let mut sum = values[i].map(|value| own * value);
                for &(other, weight) in self.around(i) {
                    let other = values[other as usize];
                    (0..N).for_each(|k| sum[k] -= time * weight * other[k]);
                }
                sum
            };
            (0..values.len()).into_par_iter().map(at).collect()
        };
        let eased = |rest: &[[f32; N]]| -> Vec<[f32; N]> {
            let at = |(i, rest): (usize, &[f32; N])| rest.map(|it| it / (own[i] + time * self.sums[i]));
            rest.par_iter().enumerate().map(at).collect()
        };

        let mut result = first.to_vec();
        let left = apply(&result);
        let rest = |(right, left): (&[f32; N], &[f32; N])| std::array::from_fn(|k| right[k] - left[k]);
        let mut rest: Vec<[f32; N]> = right.par_iter().zip(&left).map(rest).collect();
        let mut way = eased(&rest);
        let mut size = dot(&rest, &way);
        let whole = dot(right, &eased(right));
        let least: [f64; N] = std::array::from_fn(|k| (EXACT_ENOUGH * size[k]).max(ROUNDING * whole[k]));
        let is_done = |size: &[f64; N]| (0..N).all(|k| size[k] <= least[k]);
        for _ in 0..most_steps {
            if is_done(&size) {
                break;
            }
            let applied = apply(&way);
            let steep = dot(&way, &applied);
            let step: [f32; N] = std::array::from_fn(|k| ratio(size[k], steep[k]));
            add(&mut result, &way, step);
            add(&mut rest, &applied, step.map(|step| -step));
            let next = eased(&rest);
            let new_size = dot(&rest, &next);
            let share: [f32; N] = std::array::from_fn(|k| ratio(new_size[k], size[k]));
            way.par_iter_mut().zip(&next).for_each(|(way, next)| {
                *way = std::array::from_fn(|k| next[k] + share[k] * way[k]);
            });
            size = new_size;
        }
        result
    }
}

fn ratio(part: f64, whole: f64) -> f32 {
    if whole > 0.0 { (part / whole) as f32 } else { 0.0 }
}

/// Adds a multiple of other values.
fn add<const N: usize>(values: &mut [[f32; N]], others: &[[f32; N]], times: [f32; N]) {
    values.par_iter_mut().zip(others).for_each(|(value, other)| {
        (0..N).for_each(|k| value[k] += times[k] * other[k]);
    });
}

/// The sum of all products, one for each kind of value. Added up in fixed parts, so that the number of threads changes
/// nothing.
fn dot<const N: usize>(some: &[[f32; N]], others: &[[f32; N]]) -> [f64; N] {
    let add = |mut sum: [f64; N], more: [f64; N]| {
        (0..N).for_each(|k| sum[k] += more[k]);
        sum
    };
    let product = |(a, b): (&[f32; N], &[f32; N])| std::array::from_fn(|k| f64::from(a[k] * b[k]));
    let part = |(a, b): (&[[f32; N]], &[[f32; N]])| a.iter().zip(b).map(product).fold([0.0; N], add);
    let parts: Vec<_> = some.par_chunks(8192).zip(others.par_chunks(8192)).map(part).collect();
    parts.into_iter().fold([0.0; N], add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::sheet;

    #[test]
    fn what_spreads_gets_flat_but_not_less() {
        let mesh = sheet(40, |_, _| 0).mesh;
        let net = Net::new(&mesh, |_| true);
        let mut values = vec![[0.0, 1.0]; mesh.positions.len()];
        let middle = 20 * 41 + 20;
        values[middle][0] = 1.0;
        let sum = |values: &[[f32; 2]]| -> f32 { values.iter().zip(&net.areas).map(|(v, a)| v[0] * a).sum() };
        let before = sum(&values);
        let mut last = 1.0;
        for reach in [1.0, 4.0] {
            let spread = net.spread(&values, reach);
            assert!((sum(&spread) - before).abs() < 1e-3, "{}", sum(&spread));
            assert!(spread[middle][0] < 0.6 * last && spread[middle][0] > spread[middle + 3][0]);
            assert!(spread.iter().all(|value| (value[1] - 1.0).abs() < 1e-3), "what is even stays even");
            last = spread[middle][0];
        }
    }
}
