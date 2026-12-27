//! From noise to a result in 12 steps. The arithmetic between the passes runs in f64 on the processor.

use crate::{Result, decoder::CHANNELS};

/// How a stage goes from noise to its result.
pub struct Plan {
    /// Moves the steps towards the noisy side.
    pub shift: f64,
    /// How much of the guided direction gets the spread of the unguided one. `None`: no step is guided.
    pub rescale: Option<f64>,
}

/// For the structure.
pub const STRUCTURE: Plan = Plan { shift: 5., rescale: Some(0.7) };
/// For the shape, at 512 and 1024.
pub const SHAPE: Plan = Plan { shift: 3., rescale: Some(0.5) };
/// For the colours.
pub const COLORS: Plan = Plan { shift: 3., rescale: None };

/// The direction, of length 1, that tells voxels whose surface came out in flat facets from all others. It was found with a
/// logistic regression on the normalised numbers of our own models of eight subjects.
const FLAT: [f64; CHANNELS] = [
    -0.230447, 0.159627, -0.086061, 0.098133, 0.517740, -0.147651, -0.239936, -0.045288, -0.018102, 0.104833,
    -0.032079, -0.430355, 0.098489, -0.278964, -0.097729, -0.004958, 0.160941, -0.047285, 0.019460, 0.110999,
    0.179598, 0.138776, 0.018499, -0.106453, -0.126977, 0.146403, -0.161263, 0.261043, -0.013550, -0.063074,
    0.040356, 0.136856,
];
/// What lies farther along [`FLAT`] comes out in facets, for example fur.
const MOST_FLAT: f64 = -0.6;
/// A shape whose middle doesn't lie farther than this is left alone. Many that lie farther come out smooth by themselves
/// too; the limit changes some of them a little.
const SMOOTH: f64 = -0.4;
/// A shape whose middle lies farther than this is meant to have flat sides.
const FLAT_SIDED: f64 = 0.25;

/// Keeps smooth and furry shapes from coming out in facets.
pub struct Limit {
    /// How flat the draft is that the model is made from, see [`flatness`]. It has decided whether flat sides are meant.
    pub draft: Option<f64>,
}

impl Limit {
    /// Moves what lies too far along [`FLAT`] back to the limit, and only along it.
    fn apply(&self, end: &mut [f64]) {
        let flatness = flatness(end);
        if self.draft.unwrap_or(flatness) > FLAT_SIDED || flatness <= SMOOTH {
            return;
        }
        for voxel in end.as_chunks_mut().0 {
            let too_far = (along(voxel) - MOST_FLAT).max(0.);
            voxel.iter_mut().zip(FLAT).for_each(|(value, flat)| *value -= too_far * flat);
        }
    }
}

fn along(voxel: &[f64; CHANNELS]) -> f64 {
    voxel.iter().zip(FLAT).map(|(value, flat)| value * flat).sum()
}

/// How far the middle one of all voxels lies along [`FLAT`]. Of normalised numbers.
pub fn flatness(shape: &[f64]) -> f64 {
    let mut all: Vec<f64> = shape.as_chunks().0.iter().map(along).collect();
    all.sort_unstable_by(f64::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(0.)
}

const STEPS: usize = 12;
const GUIDANCE: f64 = 7.5;
const SIGMA: f64 = 1e-5;

impl Plan {
    /// The 13 times from 1 (noise) to 0 (done). In f64: one of them is exactly 0.6, where the guidance ends.
    fn times(&self) -> Vec<f64> {
        let even = (0..=STEPS).map(|i| if i == STEPS { 0. } else { 1. + i as f64 * (-1. / STEPS as f64) });
        even.map(|t| self.shift * t / (1. + (self.shift - 1.) * t)).collect()
    }
}

/// Whether the network runs twice at this time, with and without the picture.
fn is_guided(t: f64) -> bool {
    (0.6..=1.).contains(&t)
}

/// Away from what the network would do without the picture, with the spread kept in check.
fn guide(rescale: f64, limit: Option<&Limit>, x: &[f32], t: f64, with: &[f32], without: &[f32]) -> Vec<f32> {
    let (a, b) = (1. - SIGMA, SIGMA + (1. - SIGMA) * t);
    let end = |x: f32, v: f64| a * x as f64 - b * v;
    let guided = |i: usize| GUIDANCE * with[i] as f64 + (1. - GUIDANCE) * without[i] as f64;
    let plain: Vec<f64> = x.iter().zip(with).map(|(x, v)| end(*x, *v as f64)).collect();
    let mut far: Vec<f64> = x.iter().enumerate().map(|(i, x)| end(*x, guided(i))).collect();
    let factor = rescale * spread(&plain) / spread(&far) + 1. - rescale;
    far.iter_mut().for_each(|end| *end *= factor);
    if let Some(limit) = limit {
        limit.apply(&mut far);
    }
    x.iter().zip(&far).map(|(x, end)| ((a * *x as f64 - end) / b) as f32).collect()
}

fn spread(v: &[f64]) -> f64 {
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

/// One step from time `t` to `next`.
fn step(x: &[f32], direction: &[f32], t: f64, next: f64) -> Vec<f32> {
    x.iter().zip(direction).map(|(x, v)| (*x as f64 - (t - next) * *v as f64) as f32).collect()
}

/// All steps. `pass(state, time, with_picture)` runs the network once.
pub fn run(
    plan: &Plan,
    limit: Option<&Limit>,
    noise: Vec<f32>,
    mut pass: impl FnMut(&[f32], f64, bool) -> Result<Vec<f32>>,
) -> Result<Vec<f32>> {
    let mut x = noise;
    for pair in plan.times().windows(2) {
        let t = pair[0];
        let mut direction = pass(&x, t, true)?;
        if let Some(rescale) = plan.rescale.filter(|_| is_guided(t)) {
            direction = guide(rescale, limit, &x, t, &direction, &pass(&x, t, false)?);
        }
        x = step(&x, &direction, t, pair[1]);
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_those_of_numpy() {
        // shift * t / (1 + (shift - 1) * t) for t in numpy.linspace(1, 0, 13)
        let structure = [
            1.0,
            0.9821428571428572,
            0.9615384615384615,
            0.9375,
            0.9090909090909092,
            0.875,
            0.8333333333333334,
            0.7812500000000001,
            0.7142857142857144,
            0.625,
            0.5000000000000001,
            0.3125000000000001,
            0.0,
        ];
        let shape = [
            1.0,
            0.9705882352941178,
            0.9374999999999999,
            0.9,
            0.8571428571428571,
            0.8076923076923076,
            0.75,
            0.6818181818181819,
            0.6,
            0.5,
            0.3750000000000001,
            0.21428571428571436,
            0.0,
        ];
        assert_eq!((STRUCTURE.times(), SHAPE.times()), (structure.to_vec(), shape.to_vec()));
    }

    /// Made-up numbers that lie `flatness` along [`FLAT`], and a little apart from each other.
    fn shape(flatness: f64) -> Vec<f64> {
        let voxel = |i: usize| {
            let apart = 0.2 * (i as f64 - 3.);
            (0..CHANNELS).map(move |j| (flatness + apart) * FLAT[j] + 0.3 * ((i * 7 + j * 3) as f64).sin())
        };
        let all: Vec<f64> = (0..7).flat_map(voxel).collect();
        let too_far = super::flatness(&all) - flatness;
        all.iter().enumerate().map(|(i, value)| value - too_far * FLAT[i % CHANNELS]).collect()
    }

    #[test]
    fn what_is_too_flat_moves_to_the_limit_and_nowhere_else() {
        let length: f64 = FLAT.iter().map(|value| value * value).sum();
        assert!((length - 1.).abs() < 1e-5, "{length}");
        let before = shape(-0.3);
        let mut after = before.clone();
        Limit { draft: None }.apply(&mut after);
        let mut moved = 0;
        for (before, after) in before.as_chunks().0.iter().zip(after.as_chunks().0) {
            let by = along(after) - along(before);
            if along(before) <= MOST_FLAT {
                assert_eq!(before, after);
                continue;
            }
            moved += 1;
            assert!((along(after) - MOST_FLAT).abs() < 1e-5);
            for ((before, after), flat) in before.iter().zip(after).zip(FLAT) {
                assert!((after - before - by * flat).abs() < 1e-5);
            }
        }
        assert!(moved > 3);
    }

    #[test]
    fn flat_sides_and_smooth_shapes_stay_as_they_are() {
        let is_changed = |flatness, draft| {
            let before = shape(flatness);
            let mut after = before.clone();
            Limit { draft }.apply(&mut after);
            before != after
        };
        assert!(!is_changed(-0.45, None) && !is_changed(0.3, None));
        assert!(is_changed(-0.35, None) && is_changed(0.2, None));
        // The draft has decided whether flat sides are meant.
        assert!(!is_changed(0.2, Some(0.3)) && is_changed(0.3, Some(0.2)));
        assert!(!is_changed(-0.45, Some(0.2)));
    }

    #[test]
    fn only_guided_steps_are_limited() {
        // The network says "stay", first with and then without the picture.
        let noise: Vec<f32> = shape(-0.3).iter().map(|value| *value as f32).collect();
        let pass =
            |_: &[f32], t: f64, with: bool| Ok(vec![if with { t as f32 / 10. } else { 0. }; noise.len()]);
        let run = |limit| run(&SHAPE, limit, noise.clone(), pass).unwrap();
        assert_ne!(run(None), run(Some(&Limit { draft: None })));
        assert_eq!(run(None), run(Some(&Limit { draft: Some(0.3) })));
        let direction = vec![0.1; noise.len()];
        let plain = guide(0.5, None, &noise, 1., &direction, &direction);
        assert_ne!(plain, guide(0.5, Some(&Limit { draft: None }), &noise, 1., &direction, &direction));
    }

    #[test]
    fn number_of_passes_is_that_of_the_original() {
        let passes = |plan| {
            let mut count = 0;
            let pass = |_: &[f32], _, _| {
                count += 1;
                Ok(vec![0.1, 0.2])
            };
            run(plan, None, vec![1., 2.], pass).unwrap();
            count
        };
        assert_eq!([&STRUCTURE, &SHAPE, &COLORS].map(passes), [22, 21, 12]);
    }
}
