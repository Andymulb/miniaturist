//! Areas of one filament on a surface. Each border between two of them costs filament changes, so tiny ones have to go.

use std::collections::{BTreeMap, BTreeSet};

use miniaturist_figure::Piece;
use miniaturist_geometry::{Mesh, connected, glam::Vec3};
use rayon::prelude::*;

/// Areas smaller than this, in mm², go to a neighbour.
pub(crate) const LEAST: f64 = 6.0;

/// Triangles of one filament that hang together.
struct Area {
    /// In mm².
    size: f64,
    filament: u8,
    /// Some of it is on the figure. On the base and in the name, a small area is meant like that, such as the inside of an "o".
    is_at_figure: bool,
    /// Somebody has set it by hand.
    is_kept: bool,
    /// The areas beside it, with the length of the common border in mm.
    borders: BTreeMap<usize, f64>,
}

/// The size of each triangle in mm².
pub(crate) fn sizes(mesh: &Mesh) -> Vec<f64> {
    let size = |&triangle: &[u32; 3]| {
        let [a, b, c] = mesh.corners(triangle).map(|corner| corner.as_dvec3());
        (b - a).cross(c - a).length() / 2.0
    };
    mesh.triangles.par_iter().map(size).collect()
}

/// Gives every area below [`LEAST`] to the neighbour with the longest common border, the smallest first. One without any
/// neighbour, a loose bit, gets the filament of the nearest place on the figure. `filaments` and `sizes` hold one value for
/// each triangle of the closed mesh. `is_kept` says which triangles somebody has coloured by hand.
pub(crate) fn tidy(
    mesh: &Mesh,
    pieces: &[Piece],
    sizes: &[f64],
    is_kept: impl Fn(usize) -> bool,
    filaments: &mut [u8],
) {
    let (numbers, mut areas) = find(mesh, pieces, sizes, is_kept, filaments);
    let is_too_small =
        |area: &Area| area.is_at_figure && !area.is_kept && area.size < LEAST && !area.borders.is_empty();
    // Sizes are positive, so their bits have the same order.
    let place = |index: usize, area: &Area| (area.size.to_bits(), index);
    let mut waiting: BTreeSet<_> = areas
        .iter()
        .enumerate()
        .filter(|(_, area)| is_too_small(area))
        .map(|(i, area)| place(i, area))
        .collect();
    // What an area became part of.
    let mut joined: Vec<Option<usize>> = vec![None; areas.len()];
    while let Some((_, small)) = waiting.pop_first() {
        // What is set by hand keeps its shape, so it only grows if nothing else is there.
        let by_hand = |area: &usize| areas[*area].is_kept;
        let longest = areas[small]
            .borders
            .iter()
            .max_by(|a, b| by_hand(b.0).cmp(&by_hand(a.0)).then(a.1.total_cmp(b.1)).then(b.0.cmp(a.0)));
        let Some((&neighbour, _)) = longest else { continue };
        let filament = areas[neighbour].filament;
        areas[small].filament = filament;
        // It can touch several areas of this filament. All of them are one now.
        let same = areas[small].borders.keys().copied().filter(|&other| areas[other].filament == filament);
        for other in same.collect::<Vec<_>>() {
            waiting.remove(&place(other, &areas[other]));
            joined[other] = Some(small);
            absorb(&mut areas, small, other);
        }
        if is_too_small(&areas[small]) {
            waiting.insert(place(small, &areas[small]));
        }
    }
    let last = |mut index: usize| {
        while let Some(next) = joined[index] {
            index = next;
        }
        areas[index].filament
    };
    let now: Vec<u8> = (0..areas.len()).map(last).collect();
    filaments.par_iter_mut().zip(&numbers).for_each(|(filament, &number)| *filament = now[number as usize]);

    let is_loose = |area: &Area| {
        area.is_at_figure && !area.is_kept && area.size > 0.0 && area.size < LEAST && area.borders.is_empty()
    };
    // Areas that became part of another one have no borders either, and what they were joined to isn't loose.
    let loose = (0..areas.len()).filter(|&area| joined[area].is_none() && is_loose(&areas[area]));
    for area in loose.collect::<Vec<_>>() {
        if let Some(filament) = beside(mesh, pieces, &numbers, area as u32, filaments) {
            let own = filaments.par_iter_mut().zip(&numbers).filter(|(_, number)| **number == area as u32);
            own.for_each(|(own, _)| *own = filament);
        }
    }
}

/// The filament of the figure nearest to a loose bit.
fn beside(mesh: &Mesh, pieces: &[Piece], numbers: &[u32], area: u32, filaments: &[u8]) -> Option<u8> {
    let middle = |i: usize| mesh.corners(mesh.triangles[i]).iter().sum::<Vec3>() / 3.0;
    let own = middle(numbers.iter().position(|&number| number == area)?);
    let others = (0..numbers.len()).into_par_iter();
    let others = others.filter(|&i| numbers[i] != area && pieces[i] == Piece::Figure);
    let far = others.map(|i| (middle(i).distance_squared(own), i));
    far.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, i)| filaments[i])
}

/// Makes a neighbour part of an area.
fn absorb(areas: &mut [Area], area: usize, neighbour: usize) {
    let gone = std::mem::take(&mut areas[neighbour].borders);
    for (other, length) in gone.into_iter().filter(|(other, _)| *other != area) {
        areas[other].borders.remove(&neighbour);
        *areas[other].borders.entry(area).or_default() += length;
        *areas[area].borders.entry(other).or_default() += length;
    }
    areas[area].borders.remove(&neighbour);
    areas[area].size += areas[neighbour].size;
    areas[area].is_at_figure |= areas[neighbour].is_at_figure;
    areas[area].is_kept |= areas[neighbour].is_kept;
}

/// The number of the area of each triangle, and all areas in the order of their first triangle.
fn find(
    mesh: &Mesh,
    pieces: &[Piece],
    sizes: &[f64],
    is_kept: impl Fn(usize) -> bool,
    filaments: &[u8],
) -> (Vec<u32>, Vec<Area>) {
    let neighbours = neighbours(mesh);
    let same = |[a, b]: &[u32; 2]| filaments[*a as usize] == filaments[*b as usize];
    let mut numbers = connected(mesh.triangles.len(), neighbours.iter().map(|(pair, _)| *pair).filter(same));
    let mut areas = Vec::<Area>::new();
    for i in 0..numbers.len() {
        // Until here, an area has the number of its first triangle.
        let first = numbers[i] as usize;
        numbers[i] = if first == i { areas.len() as u32 } else { numbers[first] };
        if first == i {
            let filament = filaments[i];
            let (is_at_figure, is_kept) = (false, false);
            areas.push(Area { size: 0.0, filament, is_at_figure, is_kept, borders: BTreeMap::new() });
        }
        let area = &mut areas[numbers[i] as usize];
        area.size += sizes[i];
        area.is_at_figure |= pieces[i] == Piece::Figure;
        area.is_kept |= is_kept(i);
    }
    for (pair, edge) in neighbours {
        let [a, b] = pair.map(|triangle| numbers[triangle as usize] as usize);
        if a != b {
            let [from, to] = edge.map(|point| mesh.positions[point as usize].as_dvec3());
            let length = from.distance(to);
            *areas[a].borders.entry(b).or_default() += length;
            *areas[b].borders.entry(a).or_default() += length;
        }
    }
    (numbers, areas)
}

/// All pairs of triangles with the edge that they share.
fn neighbours(mesh: &Mesh) -> Vec<([u32; 2], [u32; 2])> {
    let edges = |(i, &[a, b, c]): (usize, &[u32; 3])| {
        [(a, b), (b, c), (c, a)].map(|(a, b)| ([a.min(b), a.max(b)], i as u32))
    };
    let mut edges: Vec<_> = mesh.triangles.par_iter().enumerate().flat_map_iter(edges).collect();
    edges.par_sort_unstable();
    let pairs = edges.par_windows(2).filter(|pair| pair[0].0 == pair[1].0);
    pairs.map(|pair| ([pair[0].1, pair[1].1], pair[0].0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{Painted, on_base, sheet};

    /// How large each area is that isn't wholly on the base or in the name, with its filament.
    fn on_figure(painted: &Painted, filaments: &[u8]) -> Vec<(f64, u8)> {
        let Painted { mesh, pieces, .. } = painted;
        let (_, areas) = find(mesh, pieces, &sizes(mesh), |_| false, filaments);
        areas.iter().filter(|area| area.is_at_figure).map(|area| (area.size, area.filament)).collect()
    }

    #[test]
    fn small_areas_go_to_the_longest_border() {
        // A stripe of 2 x 2 mm between two halves. It touches the left one, 1, on three sides.
        let painted = sheet(20, |x, y| match (x, y) {
            (8..10, 4..6) => 2,
            (..10, _) => 1,
            _ => 0,
        });
        let mut filaments = painted.filaments.clone();
        tidy(&painted.mesh, &painted.pieces, &sizes(&painted.mesh), |_| false, &mut filaments);
        assert_eq!(filaments, sheet(20, |x, _| u8::from(x < 10)).filaments);
        // An area just large enough stays.
        let large = sheet(20, |x, y| u8::from(x < 3 && y < 2));
        let mut filaments = large.filaments.clone();
        tidy(&large.mesh, &large.pieces, &sizes(&large.mesh), |_| false, &mut filaments);
        assert_eq!(filaments, large.filaments);
    }

    #[test]
    fn many_specks_become_one_area() {
        let painted = sheet(20, |x, y| ((x + y) % 2) as u8);
        let mut filaments = painted.filaments.clone();
        tidy(&painted.mesh, &painted.pieces, &sizes(&painted.mesh), |_| false, &mut filaments);
        assert!(on_figure(&painted, &filaments).iter().all(|(size, _)| *size >= LEAST));
        let mut again = painted.filaments.clone();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        pool.install(|| tidy(&painted.mesh, &painted.pieces, &sizes(&painted.mesh), |_| false, &mut again));
        assert!(filaments == again, "threads make no difference");
    }

    #[test]
    fn a_loose_bit_looks_like_what_is_beside_it() {
        // Two sheets that don't touch, and a small one closer to the second.
        let part = |x: u32| {
            if x < 20 {
                0
            } else if x < 38 {
                1
            } else {
                2
            }
        };
        let mut painted = sheet(40, |x, _| part(x));
        let is_kept = |i: usize| !matches!(i / 2 % 40, 19 | 37) && (i / 2 % 40 < 38 || i / 80 < 2);
        let keep = |i: &usize| is_kept(*i);
        let kept: Vec<usize> = (0..painted.filaments.len()).filter(keep).collect();
        painted.mesh.triangles = kept.iter().map(|&i| painted.mesh.triangles[i]).collect();
        let mut filaments: Vec<u8> = kept.iter().map(|&i| painted.filaments[i]).collect();
        let pieces = vec![Piece::Figure; kept.len()];
        assert_eq!(filaments.iter().filter(|filament| **filament == 2).count(), 8);
        tidy(&painted.mesh, &pieces, &sizes(&painted.mesh), |_| false, &mut filaments);
        assert_eq!(filaments.iter().map(|&filament| usize::from(filament == 2)).sum::<usize>(), 0);
        assert_eq!(filaments.last(), Some(&1));
    }

    #[test]
    fn the_joined_whole_is_tidy_with_feet_and_letters() {
        let painted = on_base("oe", |place, piece| match piece {
            Piece::Name => 2,
            Piece::Base => 1,
            // A marking that ends at the feet leaves a crumb beside the base.
            Piece::Figure if place.x > 27.0 && place.z < 5.0 => 3,
            Piece::Figure => 0,
        });
        let before = on_figure(&painted, &painted.filaments);
        assert!(before.iter().any(|(size, _)| *size < LEAST), "there is something to do: {before:?}");
        let mut filaments = painted.filaments.clone();
        let Painted { mesh, pieces, .. } = &painted;
        tidy(mesh, pieces, &sizes(mesh), |_| false, &mut filaments);
        let after = on_figure(&painted, &filaments);
        assert!(after.iter().all(|(size, _)| *size >= LEAST), "{after:?}");
        // The base inside of the letters stays, and so do the letters.
        let on_top = |piece| {
            (0..pieces.len()).filter(move |&i| pieces[i] == piece).map(|i| filaments[i]).collect::<Vec<_>>()
        };
        assert!(on_top(Piece::Name).iter().all(|filament| *filament == 2));
        assert!(on_top(Piece::Base).iter().all(|filament| *filament == 1));
        let (_, areas) = find(mesh, pieces, &sizes(mesh), |_| false, &filaments);
        let mut base: Vec<_> = areas.iter().filter(|area| area.filament == 1).map(|area| area.size).collect();
        base.sort_by(f64::total_cmp);
        assert!(
            base.len() == 3 && base[0] < LEAST,
            "the inside of the o, that of the e, and the rest: {base:?}"
        );
    }
}
