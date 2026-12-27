//! What a printer with one nozzle meets, layer by layer.

use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

use crate::MOST_FILAMENTS;

/// Triangles that one thread cuts at once.
const CHUNK: usize = 20_000;

/// Length of the outline of each filament in one layer, in mm.
type Outline = [f32; MOST_FILAMENTS];

/// How often a printer changes the filament if it prints each layer in the best order. `layer` is the height of a layer in
/// mm, and `filaments` holds one number for each triangle. The figure stands on z = 0.
pub(crate) fn changes(mesh: &Mesh, filaments: &[u8], layer: f32) -> usize {
    // An outline as short as two layers are high doesn't become a line of its own.
    let least = 2.0 * layer;
    let mut cost = [0; MOST_FILAMENTS];
    for outline in outlines(mesh, filaments, layer) {
        let used: Vec<_> = (0..MOST_FILAMENTS).filter(|&filament| outline[filament] > least).collect();
        if !used.is_empty() {
            cost = after(cost, &used);
        }
    }
    cost.into_iter().min().unwrap_or(0)
}

/// The fewest changes until a layer is done, for each filament with which it can end. `before` is the same for the layer
/// below.
fn after(before: [usize; MOST_FILAMENTS], used: &[usize]) -> [usize; MOST_FILAMENTS] {
    std::array::from_fn(|last| {
        if !used.contains(&last) {
            return usize::MAX / 2; // More than any print has.
        }
        let from = |first: usize| {
            // Each filament comes once. Only the one that is in the nozzle already saves a change, unless it has to be the
            // last one too.
            let is_ready = used.contains(&first) && (first != last || used.len() == 1);
            before[first] + used.len() - usize::from(is_ready)
        };
        (0..MOST_FILAMENTS).map(from).min().unwrap_or(0)
    })
}

/// How long the outline of each filament is in each layer, cut in the middle of the layer.
fn outlines(mesh: &Mesh, filaments: &[u8], layer: f32) -> Vec<Outline> {
    let top = mesh.bounds().map_or(0.0, |bounds| bounds.max.z);
    let count = (top / layer).ceil() as usize;
    let of_chunk = |(triangles, filaments): (&[[u32; 3]], &[u8])| {
        let mut outlines = vec![Outline::default(); count];
        for (&triangle, &filament) in triangles.iter().zip(filaments) {
            let corners = mesh.corners(triangle);
            let heights = corners.map(|corner| corner.z);
            let [low, high] = [heights.into_iter().reduce(f32::min), heights.into_iter().reduce(f32::max)]
                .map(|height| height.unwrap_or(0.0));
            let first = (low / layer - 0.5).ceil().max(0.0) as usize;
            for (number, outline) in outlines.iter_mut().enumerate().skip(first) {
                let height = (number as f32 + 0.5) * layer;
                if height >= high {
                    break;
                }
                outline[usize::from(filament)] += cut(corners, height);
            }
        }
        outlines
    };
    let chunks: Vec<_> =
        mesh.triangles.par_chunks(CHUNK).zip(filaments.par_chunks(CHUNK)).map(of_chunk).collect();
    // One after the other, so that the sums are always the same.
    let sum = |layer: usize| {
        std::array::from_fn(|filament| chunks.iter().map(|chunk| chunk[layer][filament]).sum())
    };
    (0..count).map(sum).collect()
}

/// Length of the line in which a triangle meets a height.
fn cut([a, b, c]: [Vec3; 3], height: f32) -> f32 {
    let mut ends = [(a, b), (b, c), (c, a)]
        .into_iter()
        .filter(|(from, to)| (from.z <= height) != (to.z <= height))
        .map(|(from, to)| from.lerp(to, (height - from.z) / (to.z - from.z)));
    match (ends.next(), ends.next()) {
        (Some(one), Some(other)) => one.distance(other),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::tower;

    #[test]
    fn counts_like_a_person_does() {
        // Five layers of 0.2 mm in each case. The letters say which filaments are in a layer.
        let cases: [(&[&[u8]], usize); 6] = [
            (&[&[0], &[0], &[0], &[0], &[0]], 0),
            (&[&[0], &[0], &[1], &[1], &[1]], 1),
            // Black and white side by side: one change in each layer.
            (&[&[0, 1], &[0, 1], &[0, 1], &[0, 1], &[0, 1]], 5),
            // The base first, then figure and name side by side, then only the figure.
            (&[&[1], &[1], &[0, 2], &[0, 2], &[0]], 1 + 1 + 1),
            // Two in each layer, but the next layer begins with the filament that ended the one below.
            (&[&[0, 1], &[1, 2], &[2, 0], &[0, 1], &[1, 2]], 5),
            (&[&[0, 1, 2, 3], &[0, 1, 2, 3], &[0], &[3], &[3]], 3 + 3 + 1),
        ];
        for (layers, expected) in cases {
            let painted = tower(layers);
            assert_eq!(changes(&painted.mesh, &painted.filaments, 0.2), expected, "{layers:?}");
        }
        // Twice as many layers of half the height.
        let painted = tower(&[&[0, 1][..]; 5]);
        assert_eq!(changes(&painted.mesh, &painted.filaments, 0.1), 10);
    }
}
