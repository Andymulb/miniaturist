//! Connected parts and hidden spaces.

use super::runs::{Links, Neighbors, OUTSIDE, Runs, Scope};
use crate::Grid;

/// Connected parts of a grid.
#[derive(Clone, Debug)]
pub struct Parts {
    /// 0 for empty cells, otherwise the number of the part, counted from 1 in the order of the first cell.
    pub labels: Grid<u32>,
    /// Number of cells per part; entry 0 belongs to part 1.
    pub sizes: Vec<usize>,
}

/// Sets every empty cell that can't be reached from the border of the grid through faces of empty cells.
pub fn fill_holes(set: &mut Grid<bool>) {
    let runs = Runs::find(set, false);
    let links = runs.connect(Scope::Grid(Neighbors::Faces));
    runs.connect_border(&links);
    runs.paint(&mut set.cells, |run| (links.first(run) != OUTSIDE).then_some(true));
}

/// Finds the connected parts of the set cells.
pub fn parts(set: &Grid<bool>, neighbors: Neighbors) -> Parts {
    label(set, Scope::Grid(neighbors))
}

/// Finds the connected parts (by faces) within each horizontal layer. Numbers go on from layer to layer.
pub fn parts_in_layers(set: &Grid<bool>) -> Parts {
    label(set, Scope::Layers)
}

/// Keeps only the largest connected part (by faces), the first one if several have the same size.
pub fn keep_largest(set: &mut Grid<bool>) {
    let runs = Runs::find(set, true);
    let (numbers, sizes) = number_parts(&runs, runs.connect(Scope::Grid(Neighbors::Faces)));
    let largest = sizes.iter().max();
    let Some(index) = sizes.iter().position(|size| Some(size) == largest) else { return };
    runs.paint(&mut set.cells, |run| (numbers[run] as usize != index + 1).then_some(false));
}

fn label(set: &Grid<bool>, scope: Scope) -> Parts {
    let runs = Runs::find(set, true);
    let (numbers, sizes) = number_parts(&runs, runs.connect(scope));
    let mut labels = Grid::filled(set.size, set.origin, set.pitch, 0);
    runs.paint(&mut labels.cells, |run| Some(numbers[run]));
    Parts { labels, sizes }
}

/// The number of the part that each run belongs to, and the number of cells per part.
fn number_parts(runs: &Runs, links: Links) -> (Vec<u32>, Vec<usize>) {
    let mut numbers = links.into_numbers();
    let mut sizes = Vec::new();
    for (run, cells) in runs.iter() {
        let link = numbers[run] as usize;
        numbers[run] = if link == run {
            sizes.push(0);
            sizes.len() as u32
        } else {
            // Links lead to earlier runs, so this one already holds the number of the part.
            numbers[link]
        };
        sizes[numbers[run] as usize - 1] += cells.len();
    }
    (numbers, sizes)
}

#[cfg(test)]
mod tests {
    use glam::{IVec3, UVec3, Vec3};

    use super::*;
    use crate::voxel::testing::speckles;

    /// Finds the parts by walking from cell to cell with the steps that are `allowed`.
    fn walk(set: &Grid<bool>, allowed: fn(IVec3) -> bool) -> (Vec<u32>, Vec<usize>) {
        let steps = (0..27).map(|i| IVec3::new(i % 3, i / 3 % 3, i / 9) - 1).filter(|&step| allowed(step));
        let steps: Vec<_> = steps.collect();
        let (mut labels, mut sizes) = (vec![0; set.cells.len()], Vec::new());
        for start in 0..set.cells.len() {
            if !set.cells[start] || labels[start] > 0 {
                continue;
            }
            let number = sizes.len() as u32 + 1;
            labels[start] = number;
            let mut found = vec![start];
            let mut done = 0;
            while let Some(&cell) = found.get(done) {
                done += 1;
                for step in &steps {
                    let next = (set.cell(cell).as_ivec3() + step).as_uvec3();
                    if next.cmplt(set.size).all()
                        && set.cells[set.index(next)]
                        && labels[set.index(next)] == 0
                    {
                        labels[set.index(next)] = number;
                        found.push(set.index(next));
                    }
                }
            }
            sizes.push(done);
        }
        (labels, sizes)
    }

    const BY_FACES: fn(IVec3) -> bool = |step| step.length_squared() == 1;
    const IN_LAYERS: fn(IVec3) -> bool = |step| step.length_squared() == 1 && step.z == 0;

    /// Grids with many small parts, few winding ones, and one with small holes.
    fn samples() -> impl Iterator<Item = Grid<bool>> {
        [0.05, 0.2, 0.35, 0.5, 0.65, 0.9].into_iter().map(|share| speckles([14, 12, 17], share))
    }

    #[test]
    fn finds_the_same_parts_as_a_walk() {
        for set in samples() {
            let cases = [
                (parts(&set, Neighbors::Faces), walk(&set, BY_FACES)),
                (parts(&set, Neighbors::All), walk(&set, |step| step != IVec3::ZERO)),
                (parts_in_layers(&set), walk(&set, IN_LAYERS)),
            ];
            for (parts, (labels, sizes)) in cases {
                assert_eq!((parts.labels.cells, parts.sizes), (labels, sizes));
            }
        }
    }

    #[test]
    fn fills_what_a_walk_from_the_border_misses() {
        for set in samples() {
            let empty = set.with_cells(set.cells.iter().map(|cell| !cell).collect());
            let last = set.size - 1;
            let (labels, sizes) = walk(&empty, BY_FACES);
            let mut reached = vec![false; sizes.len() + 1];
            for (i, &label) in labels.iter().enumerate() {
                let cell = set.cell(i);
                reached[label as usize] |= (cell.cmpeq(UVec3::ZERO) | cell.cmpeq(last)).any();
            }
            let expected: Vec<_> =
                labels.iter().map(|&label| label == 0 || !reached[label as usize]).collect();
            let mut filled = set.clone();
            fill_holes(&mut filled);
            assert_eq!(filled.cells, expected);
        }
    }

    #[test]
    fn keeps_the_first_of_the_largest_parts() {
        let mut set = Grid::filled(UVec3::new(8, 1, 1), Vec3::ZERO, 1.0, false);
        set.cells = "x.xx.xx.".chars().map(|cell| cell == 'x').collect();
        keep_largest(&mut set);
        assert_eq!(set.cells, "..xx....".chars().map(|cell| cell == 'x').collect::<Vec<_>>());
    }

    #[test]
    fn has_no_parts_without_set_cells() {
        for size in [UVec3::ZERO, UVec3::new(3, 0, 2), UVec3::ONE] {
            let mut set = Grid::filled(size, Vec3::ZERO, 1.0, false);
            assert!(parts(&set, Neighbors::All).sizes.is_empty());
            fill_holes(&mut set);
            keep_largest(&mut set);
            assert_eq!(set.count(), 0);
        }
    }
}
