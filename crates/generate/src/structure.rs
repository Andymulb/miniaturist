//! The structure decoder: from a small dense block of numbers to the voxels at 32^3 that the model touches.

use candle_core::{DType, Device, Tensor};

use crate::{
    Error, Result,
    layers::{Norm, fetch},
    voxels::{Conv, Voxel, neighbour_tensor},
    weights::Weights,
};

/// Numbers that the structure network has for each cell of 16^3.
pub const CHANNELS: usize = 8;
/// How many random numbers the structure starts from.
pub const NOISE: usize = 16 * 16 * 16 * CHANNELS;

/// The original keeps all cells of the first channel, then all of the second one. We keep cell by cell.
pub fn by_place(values: &[f32]) -> Vec<f32> {
    let cells = values.len() / CHANNELS;
    (0..values.len()).map(|i| values[i % CHANNELS * cells + i / CHANNELS]).collect()
}

/// The network, loaded.
pub struct StructureDecoder {
    input: Conv,
    parts: Vec<Part>,
    last_norm: Norm,
    output: Conv,
    kind: DType,
    device: Device,
}

enum Part {
    Residual {
        norm1: Norm,
        conv1: Conv,
        norm2: Norm,
        conv2: Conv,
    },
    /// Doubles the resolution.
    Grow(Conv),
}

impl StructureDecoder {
    /// Reads the file `ss_dec_conv3d_16l8_fp16`. `kind`: `F16` as the original, or `F32` to test the port itself.
    pub fn load(file: &Weights, kind: DType, device: &Device) -> Result<Self> {
        let conv = |n: &str| Conv::load_dense(file, n, kind, device);
        let norm = |n: &str| Norm::load(file, n, 1e-5, device);
        let names = (0..2).map(|i| format!("middle_block.{i}")).chain((0..8).map(|i| format!("blocks.{i}")));
        let parts = names
            .map(|n| {
                if file.has(&format!("{n}.conv.weight")) {
                    return Ok(Part::Grow(conv(&format!("{n}.conv"))?));
                }
                Ok(Part::Residual {
                    norm1: norm(&format!("{n}.norm1"))?,
                    conv1: conv(&format!("{n}.conv1"))?,
                    norm2: norm(&format!("{n}.norm2"))?,
                    conv2: conv(&format!("{n}.conv2"))?,
                })
            })
            .collect::<Result<_>>()?;
        // the two outer layers always compute in f32
        let outer = |n: &str| Conv::load_dense(file, n, DType::F32, device);
        Ok(Self {
            input: outer("input_layer")?,
            parts,
            last_norm: norm("out_layer.0")?,
            output: outer("out_layer.2")?,
            kind,
            device: device.clone(),
        })
    }

    /// Latent [16^3, 8] in f32 -> one number for each cell of 64^3; more than 0 means occupied.
    pub fn forward(&self, latent: &Tensor) -> Result<Vec<f32>> {
        let mut side = 16;
        let mut table = neighbour_tensor(&cube(side), &self.device)?;
        let mut x = self.input.forward(latent, &table)?.to_dtype(self.kind)?;
        for part in &self.parts {
            x = match part {
                Part::Residual { norm1, conv1, norm2, conv2 } => {
                    let h = conv1.forward(&norm1.forward(&x)?.silu()?, &table)?;
                    let h = conv2.forward(&norm2.forward(&h)?.silu()?, &table)?;
                    (x + h)?
                }
                Part::Grow(conv) => {
                    let h = shuffle(&conv.forward(&x, &table)?, side)?;
                    side *= 2;
                    table = neighbour_tensor(&cube(side), &self.device)?;
                    h
                }
            };
        }
        let x = self.last_norm.forward(&x.to_dtype(DType::F32)?)?.silu()?;
        fetch(&self.output.forward(&x, &table)?, "structure decoder")
    }
}

/// All cells of a cube, the last axis running fastest.
pub fn cube(side: usize) -> Vec<Voxel> {
    let s = side as i32;
    (0..s * s * s).map(|i| [i / (s * s), i / s % s, i % s]).collect()
}

/// [side^3, 8 * c] -> [(2 * side)^3, c]: the 8 values that lie next to each other become 8 cells.
fn shuffle(x: &Tensor, side: usize) -> Result<Tensor> {
    let c = x.dim(1)? / 8;
    let cells = x.reshape(&[side, side, side, c, 2, 2, 2][..])?;
    let cells = cells.permute(vec![0, 4, 1, 5, 2, 6, 3])?.contiguous()?;
    Ok(cells.reshape((8 * side * side * side, c))?)
}

/// The voxels at 32^3 of which at least one of the 8 cells at 64^3 is occupied, in order of their place.
pub fn occupied(cells: &[f32]) -> Result<Vec<Voxel>> {
    let mut found = vec![false; 32 * 32 * 32];
    for (i, _) in cells.iter().enumerate().filter(|(_, v)| **v > 0.) {
        found[(i >> 13) << 10 | (i >> 7 & 31) << 5 | i >> 1 & 31] = true;
    }
    let voxels: Vec<Voxel> = cube(32).into_iter().zip(found).filter(|(_, f)| *f).map(|(v, _)| v).collect();
    if voxels.is_empty() { Err(Error::NoShape) } else { Ok(voxels) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_marks_its_voxel() {
        let mut cells = vec![-1.; 64 * 64 * 64];
        cells[(5 * 64 + 63) * 64 + 8] = 0.1;
        assert_eq!(occupied(&cells).unwrap(), [[2, 31, 4]]);
        assert!(matches!(occupied(&[-1.; 64]), Err(Error::NoShape)));
    }

    #[test]
    fn shuffle_puts_neighbours_side_by_side() {
        let x = Tensor::arange(0f32, 16., &Device::Cpu).unwrap().reshape((1, 16)).unwrap();
        let y = shuffle(&x, 1).unwrap().to_vec2::<f32>().unwrap();
        assert_eq!(y[0], [0., 8.]);
        assert_eq!(y[1], [1., 9.]); // one step along the last axis
        assert_eq!(y[4], [4., 12.]); // one step along the first axis
    }
}
