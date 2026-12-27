//! Weighted least squares.

use std::array::from_fn;

/// Adds up what a list of residuals demands from `N` unknowns.
pub struct Equations<const N: usize> {
    matrix: [[f64; N]; N],
    vector: [f64; N],
}

impl<const N: usize> Equations<N> {
    /// `hold` says how strongly each unknown is held where it is.
    pub fn new(hold: f64) -> Self {
        let matrix = from_fn(|i| from_fn(|j| if i == j { hold } else { 0.0 }));
        Self { matrix, vector: [0.0; N] }
    }

    /// Adds a residual and how much it grows with each unknown.
    pub fn add(&mut self, residual: f64, slope: &[f64; N], weight: f64) {
        for i in 0..N {
            let weighted = weight * slope[i];
            for j in 0..=i {
                self.matrix[i][j] += weighted * slope[j];
            }
            self.vector[i] -= weighted * residual;
        }
    }

    /// The change of the unknowns that makes the residuals smallest.
    pub fn solve(&self) -> [f64; N] {
        let lower = self.lower();
        let mut x = forwards(&lower, self.vector);
        for i in (0..N).rev() {
            let sum: f64 = (i + 1..N).map(|k| lower[k][i] * x[k]).sum();
            x[i] = (x[i] - sum) / lower[i][i];
        }
        x
    }

    /// The matrix as the product of a lower triangle and its mirror image (Cholesky's method).
    fn lower(&self) -> [[f64; N]; N] {
        let mut lower = [[0.0; N]; N];
        for i in 0..N {
            for j in 0..=i {
                let sum: f64 = (0..j).map(|k| lower[i][k] * lower[j][k]).sum();
                let rest = self.matrix[i][j] - sum;
                lower[i][j] = if i == j { rest.max(f64::MIN_POSITIVE).sqrt() } else { rest / lower[j][j] };
            }
        }
        lower
    }
}

/// Solves `lower * x = right`.
fn forwards<const N: usize>(lower: &[[f64; N]; N], mut right: [f64; N]) -> [f64; N] {
    for i in 0..N {
        let sum: f64 = (0..i).map(|k| lower[i][k] * right[k]).sum();
        right[i] = (right[i] - sum) / lower[i][i];
    }
    right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_best_line() {
        // Four points on y = 2 x - 1 and one that is off, which has hardly any weight.
        let mut equations = Equations::new(0.0);
        for (x, y, weight) in
            [(0.0, -1.0, 1.0), (1.0, 1.0, 1.0), (2.0, 3.0, 2.0), (5.0, 9.0, 1.0), (3.0, 90.0, 1e-9)]
        {
            equations.add(-y, &[x, 1.0], weight);
        }
        let [slope, start] = equations.solve();
        assert!((slope - 2.0).abs() < 1e-6 && (start + 1.0).abs() < 1e-6);
    }
}
