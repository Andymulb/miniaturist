//! Voxels: who is next to whom, and the 3x3x3 convolution on them.

use candle_core::{DType, Device, Tensor};
use rayon::prelude::*;

use crate::{
    Result,
    kernels::{Call, Grid, room},
    weights::Weights,
};

/// Place of a voxel in its grid.
pub type Voxel = [i32; 3];

const NONE: u32 = u32::MAX;

/// Row of each of the 27 neighbours, `u32::MAX` where there is none. Order: (dx+1)*9 + (dy+1)*3 + (dz+1).
/// Uses a coarse grid of bricks of 8x8x8 cells; only bricks with voxels take memory.
pub fn neighbours(voxels: &[Voxel]) -> Vec<u32> {
    let max = voxels.iter().fold([0; 3], |a, b| [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]);
    // one empty cell around everything, so that no neighbour leaves the grid
    let d = max.map(|m| (m as usize + 2) / 8 + 1);
    let place = |x: usize, y: usize, z: usize| {
        (((x >> 3) * d[1] + (y >> 3)) * d[2] + (z >> 3), (x & 7) << 6 | (y & 7) << 3 | (z & 7))
    };
    let up = |v: i32| (v + 1) as usize;
    let mut brick = vec![NONE; d[0] * d[1] * d[2]];
    let mut cells: Vec<u32> = vec![];
    for (i, v) in voxels.iter().enumerate() {
        let (b, cell) = place(up(v[0]), up(v[1]), up(v[2]));
        if brick[b] == NONE {
            brick[b] = (cells.len() / 512) as u32;
            cells.resize(cells.len() + 512, NONE);
        }
        cells[brick[b] as usize * 512 + cell] = i as u32;
    }
    let mut table = vec![NONE; voxels.len() * 27];
    table.par_chunks_exact_mut(27).zip(voxels).for_each(|(row, v)| {
        let (x, y, z) = (up(v[0]), up(v[1]), up(v[2]));
        for (k, id) in row.iter_mut().enumerate() {
            let (b, cell) = place(x + k / 9 - 1, y + k / 3 % 3 - 1, z + k % 3 - 1);
            if brick[b] != NONE {
                *id = cells[brick[b] as usize * 512 + cell];
            }
        }
    });
    table
}

/// The table of [`neighbours`] on the graphics chip, [n, 27].
pub fn neighbour_tensor(voxels: &[Voxel], device: &Device) -> Result<Tensor> {
    Ok(Tensor::from_vec(neighbours(voxels), (voxels.len(), 27), device)?)
}

/// 3x3x3 convolution over voxels; missing neighbours count as zero.
/// Collects the 27 neighbours of a voxel in one row, then does one matrix product.
pub struct Conv {
    /// [27 * in, out]
    weight: Tensor,
    bias: Tensor,
}

/// Most bytes that the collected neighbours may take at once.
const PIECE: usize = 1 << 27;

impl Conv {
    /// Weights as the sparse decoder stores them: [out, 3, 3, 3, in].
    pub fn load(file: &Weights, name: &str, kind: DType, device: &Device) -> Result<Self> {
        let weight = file.get_as(&format!("{name}.weight"), kind, device)?;
        let bias = file.get_as(&format!("{name}.bias"), kind, device)?;
        Self::new(weight.flatten_from(1)?, bias)
    }

    /// Weights as a dense convolution stores them: [out, in, 3, 3, 3].
    pub fn load_dense(file: &Weights, name: &str, kind: DType, device: &Device) -> Result<Self> {
        let weight = file.get(&format!("{name}.weight"), &Device::Cpu)?;
        let weight = weight.flatten_from(2)?.transpose(1, 2)?.contiguous()?.flatten_from(1)?;
        let bias = file.get_as(&format!("{name}.bias"), kind, device)?;
        Self::new(weight.to_device(device)?.to_dtype(kind)?, bias)
    }

    /// weight [out, 27 * in], in the order of [`neighbours`]
    fn new(weight: Tensor, bias: Tensor) -> Result<Self> {
        Ok(Self { weight: weight.t()?, bias })
    }

    /// x [n, in] and the table of neighbours [n, 27] -> [n, out]
    pub fn forward(&self, x: &Tensor, table: &Tensor) -> Result<Tensor> {
        let (n, width) = x.dims2()?;
        let out_width = self.bias.dim(0)?;
        let rows = PIECE / (27 * width * x.dtype().size_in_bytes());
        // all widths but the last one of the structure decoder are multiples of 4
        let vec4 = out_width % 4 == 0;
        let (g, o) = (width / 4, out_width / 4);
        let collect = |from: usize, count: usize| -> Result<Tensor> {
            let ids = table.narrow(0, from, count)?;
            let grid = Grid::Threads([27 * g, count], [g.min(32), 27]);
            let call = Call { name: "gather", more: &[&ids], numbers: [g as u32, 0, 0, 0], grid };
            Ok(call.make(x, (count, 27 * width))?)
        };
        if !vec4 {
            return Ok(collect(0, n)?.matmul(&self.weight)?.broadcast_add(&self.bias)?);
        }
        let out = room(x, (n, out_width))?;
        for from in (0..n).step_by(rows) {
            let count = rows.min(n - from);
            let y = collect(from, count)?.matmul(&self.weight)?;
            let grid = Grid::Threads([o, count], [o.min(512), (512 / o).max(1)]);
            let call =
                Call { name: "store_bias", more: &[&y, &self.bias], numbers: [o as u32, 0, 0, 0], grid };
            call.change(&out.narrow(0, from, count)?)?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_found_by_place() {
        let voxels = [[0, 0, 0], [0, 0, 1], [7, 7, 7], [8, 8, 8], [0, 1, 0]];
        let table = neighbours(&voxels);
        let slow = |v: Voxel, k: i32| {
            let at = [v[0] + k / 9 - 1, v[1] + k / 3 % 3 - 1, v[2] + k % 3 - 1];
            voxels.iter().position(|w| *w == at).map_or(NONE, |i| i as u32)
        };
        for (i, v) in voxels.iter().enumerate() {
            for k in 0..27 {
                assert_eq!(table[i * 27 + k], slow(*v, k as i32), "voxel {i}, neighbour {k}");
            }
        }
    }

    /// Metal computes nonsense without an error if a kernel is called in a wrong way, so all widths are checked.
    #[test]
    fn convolution_is_right_for_all_widths() {
        let Ok(device) = Device::new_metal(0) else { return };
        let voxels: Vec<Voxel> =
            (0..60).map(|i| [i % 3, i / 3 % 4, i / 12]).filter(|v| v[0] != v[2]).collect();
        let table = neighbours(&voxels);
        let n = voxels.len();
        let made_up = |count: usize, step: usize| -> Vec<f32> {
            (0..count).map(|i| (i * step % 101) as f32 / 50. - 1.).collect()
        };
        for (width, out) in [(8, 512), (512, 16), (1024, 64), (32, 1), (64, 64)] {
            let (x, w, b) = (made_up(n * width, 7), made_up(out * 27 * width, 13), made_up(out, 3));
            let conv = Conv::new(
                Tensor::from_slice(&w, (out, 27 * width), &device).unwrap(),
                Tensor::from_slice(&b, out, &device).unwrap(),
            );
            let y = conv.unwrap().forward(
                &Tensor::from_slice(&x, (n, width), &device).unwrap(),
                &neighbour_tensor(&voxels, &device).unwrap(),
            );
            let y = crate::layers::fetch(&y.unwrap(), "convolution").unwrap();
            for i in 0..n {
                for o in (0..out).step_by(out.div_ceil(8)) {
                    let near = (0..27).filter(|k| table[i * 27 + k] != NONE);
                    let sum: f64 = near
                        .flat_map(|k| (0..width).map(move |c| (k, c)))
                        .map(|(k, c)| {
                            let from = table[i * 27 + k] as usize * width + c;
                            w[(o * 27 + k) * width + c] as f64 * x[from] as f64
                        })
                        .sum();
                    let want = sum + b[o] as f64;
                    let got = y[i * out + o] as f64;
                    assert!((got - want).abs() < 1e-2, "{width} -> {out}: {got} instead of {want}");
                }
            }
        }
    }
}
