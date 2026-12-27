use glam::{UVec3, Vec3};
use rayon::prelude::*;

/// A block of equal cubes ("cells") with one value each.
///
/// Cell `(x, y, z)` reaches from `origin + pitch * (x, y, z)` to `origin + pitch * (x + 1, y + 1, z + 1)`.
/// Values are stored with X running fastest, then Y, then Z.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid<T> {
    /// Number of cells along X, Y and Z.
    pub size: UVec3,
    /// Outer corner of the first cell.
    pub origin: Vec3,
    /// Edge length of a cell.
    pub pitch: f32,
    /// One value per cell.
    pub cells: Vec<T>,
}

impl<T: Copy> Grid<T> {
    /// Grid with the same value in every cell.
    pub fn filled(size: UVec3, origin: Vec3, pitch: f32, value: T) -> Self {
        Self { size, origin, pitch, cells: vec![value; size.as_usizevec3().element_product()] }
    }

    /// Grid in the same place with other values.
    pub fn with_cells<U>(&self, cells: Vec<U>) -> Grid<U> {
        debug_assert_eq!(cells.len(), self.cells.len());
        Grid { size: self.size, origin: self.origin, pitch: self.pitch, cells }
    }

    /// Position of a cell in `cells`.
    pub fn index(&self, cell: UVec3) -> usize {
        let (size, c) = (self.size.as_usizevec3(), cell.as_usizevec3());
        c.x + size.x * (c.y + size.y * c.z)
    }

    /// The cell at a position in `cells`.
    pub fn cell(&self, index: usize) -> UVec3 {
        let size = self.size.as_usizevec3();
        UVec3::new(
            (index % size.x) as u32,
            (index / size.x % size.y) as u32,
            (index / (size.x * size.y)) as u32,
        )
    }

    /// Middle of a cell.
    pub fn center(&self, cell: UVec3) -> Vec3 {
        self.origin + (cell.as_vec3() + 0.5) * self.pitch
    }

    /// Middle of the cell at a position in `cells`.
    pub fn center_at(&self, index: usize) -> Vec3 {
        self.center(self.cell(index))
    }

    /// Middles of the cells whose values are wanted.
    pub fn centers(&self, is_wanted: impl Fn(T) -> bool + Sync) -> Vec<Vec3>
    where
        T: Sync,
    {
        let wanted = (0..self.cells.len()).into_par_iter().filter(|&i| is_wanted(self.cells[i]));
        wanted.map(|i| self.center_at(i)).collect()
    }

    /// The cell that contains a point, if the point lies inside the grid.
    pub fn cell_at(&self, point: Vec3) -> Option<UVec3> {
        let p = ((point - self.origin) / self.pitch).floor();
        (p.cmpge(Vec3::ZERO).all() && p.cmplt(self.size.as_vec3()).all()).then(|| p.as_uvec3())
    }

    /// Number of cells in one horizontal layer.
    pub fn layer_len(&self) -> usize {
        self.size.x as usize * self.size.y as usize
    }
}

impl Grid<bool> {
    /// Volume of all cells that are set.
    pub fn volume(&self) -> f64 {
        self.count() as f64 * f64::from(self.pitch).powi(3)
    }

    /// Number of cells that are set.
    pub fn count(&self) -> usize {
        self.cells.par_chunks(1 << 16).map(|c| c.iter().filter(|&&v| v).count()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_cells_again() {
        let grid = Grid::filled(UVec3::new(3, 4, 5), Vec3::new(-1.0, 0.0, 2.0), 0.5, false);
        for i in 0..grid.cells.len() {
            let cell = grid.cell(i);
            assert_eq!(grid.index(cell), i);
            assert_eq!(grid.cell_at(grid.center(cell)), Some(cell));
        }
        assert_eq!(grid.cell_at(Vec3::new(-1.1, 0.0, 2.0)), None);
        assert_eq!(grid.cell_at(Vec3::new(0.5, 0.0, 2.0)), None);
    }
}
