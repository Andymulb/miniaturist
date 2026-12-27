//! Which filament each marking gets: one near its own colour, and as different from its neighbours as in the model.

use miniaturist_geometry::glam::Vec3;
use rayon::prelude::*;

use crate::{
    Colour, MOST_FILAMENTS, Markings,
    difference::{difference, lab},
};

/// The app suggests so many filaments. A fourth one hardly ever helps, and each costs hours.
const SUGGESTED: usize = 3;
/// A filament that covers less than this isn't worth its changes.
const WORTH: f32 = 0.01;
/// How much the difference to a neighbour counts beside the own colour.
const RELATION: f32 = 0.25;
/// Differences more wrong than this count the same.
const WRONG: f32 = 40.0;
/// By so much lightness, markings look for a lighter filament than their own colour: on three of eight subjects, the photo was
/// clearly lighter than the model from it. It decides only where two sets of filaments suit nearly the same.
const LIFT: f32 = 1.5;

impl Markings {
    /// The filaments that suit the figure best, the one with the largest share first. They come from `owned`. With `others`,
    /// which the print needs anyway, they are never more than a print can have.
    pub fn suggest(&self, owned: &[Colour], others: &[Colour]) -> Vec<Colour> {
        let mut owned = owned.to_vec();
        owned.sort_unstable();
        owned.dedup();
        let mut others = others.to_vec();
        others.sort_unstable();
        others.dedup();
        let fits = |set: &Vec<Colour>| {
            let new = set.iter().filter(|colour| !others.contains(colour)).count();
            new + others.len() <= MOST_FILAMENTS
        };
        let mut sets: Vec<Vec<Colour>> = vec![Vec::new()];
        let mut from = 0;
        for _ in 0..SUGGESTED {
            let last = from..sets.len();
            from = sets.len();
            for set in last {
                let larger = owned.iter().filter(|&colour| sets[set].last().is_none_or(|last| last < colour));
                let larger: Vec<_> = larger.map(|&colour| [&sets[set][..], &[colour]].concat()).collect();
                sets.extend(larger);
            }
        }
        sets.retain(|set| !set.is_empty() && fits(set));
        let cost = |set: Vec<Colour>| (self.give(&set).0, set);
        let best = sets.into_par_iter().map(cost).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Not even one fits if base and name need all of them.
        let mut set = best.map_or_else(|| others[..others.len().min(1)].to_vec(), |(_, set)| set);
        loop {
            let shares = self.shares(&set);
            let least = shares.iter().copied().fold(1.0, f32::min);
            if least >= WORTH || set.len() < 2 {
                let mut set: Vec<_> = shares.into_iter().zip(set).collect();
                set.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
                return set.into_iter().map(|(_, colour)| colour).collect();
            }
            let place = shares.iter().position(|share| *share == least);
            place.into_iter().for_each(|place| _ = set.remove(place));
        }
    }

    /// How much of the raw model each of these filaments would cover.
    fn shares(&self, filaments: &[Colour]) -> Vec<f32> {
        let all: f32 = self.found.iter().map(|marking| marking.area).sum();
        let mut shares = vec![0.0; filaments.len()];
        for (marking, of) in self.give(filaments).1.into_iter().enumerate() {
            shares[usize::from(of)] += self.found[marking].area / all;
        }
        shares
    }

    /// How badly these filaments suit the figure, and the place in the list of the one for each marking.
    pub(crate) fn give(&self, filaments: &[Colour]) -> (f32, Vec<u8>) {
        let filaments: Vec<Vec3> = filaments.iter().map(|&colour| lab(colour)).collect();
        // For each marking its neighbours, how much they count, and the difference in the model.
        let mut beside = vec![Vec::new(); self.found.len()];
        for [a, b] in self.pairs.iter().map(|pair| pair.map(|it| it as usize)) {
            let [one, other] = [&self.found[a], &self.found[b]];
            let weight = RELATION * one.area.min(other.area);
            beside[a].push((b, weight, one.colour - other.colour));
            beside[b].push((a, weight, other.colour - one.colour));
        }
        let own: Vec<Vec<f32>> = self
            .found
            .iter()
            .map(|it| (it.area, it.colour + Vec3::X * LIFT))
            .map(|(area, own)| filaments.iter().map(|&colour| area * difference(own, colour)).collect())
            .collect();
        let to_neighbours = |marking: usize, filament: usize, given: &[u8]| {
            let cost = |&(other, weight, wanted): &(usize, f32, Vec3)| {
                let is = filaments[filament] - filaments[usize::from(given[other])];
                weight * wanted.distance(is).min(WRONG)
            };
            beside[marking].iter().map(cost).sum::<f32>()
        };
        let best = |cost: &dyn Fn(usize) -> f32| {
            let all = (0..filaments.len()).map(|filament| (cost(filament), filament));
            all.reduce(|best, other| if other.0 < best.0 { other } else { best }).unwrap_or_default().1 as u8
        };
        // From the nearest filament for each marking, and from the same with all of them lighter or darker: the photo can be.
        let starts = [0.0, 8.0, -8.0].map(|lighter| {
            let nearest = |marking: &super::markings::Marking| {
                best(&|filament| difference(marking.colour + Vec3::X * lighter, filaments[filament]))
            };
            let mut given: Vec<u8> = self.found.iter().map(nearest).collect();
            for _ in 0..8 {
                let mut is_done = true;
                for marking in 0..given.len() {
                    let new =
                        best(&|filament| own[marking][filament] + to_neighbours(marking, filament, &given));
                    is_done &= new == given[marking];
                    given[marking] = new;
                }
                if is_done {
                    break;
                }
            }
            let cost = |marking: usize| {
                let filament = usize::from(given[marking]);
                // Each pair is there from both sides.
                own[marking][filament] + to_neighbours(marking, filament, &given) / 2.0
            };
            ((0..given.len()).map(cost).sum::<f32>(), given)
        });
        starts
            .into_iter()
            .reduce(|best, other| if other.0 < best.0 { other } else { best })
            .unwrap_or_default()
    }
}
