//! The two decoders: from one row of 32 numbers per voxel to voxels 16 times as fine, with 7 numbers each for the shape or
//! 6 for the colours. The one for the shape decides which voxels there are, the one for the colours follows it.
//!
//! This is where the most memory is needed, so nothing large lives longer than it must: `free` after every step, and
//! an assignment to the same name, because a new `let` would keep the tensor before it until the function ends.

use candle_core::{DType, Device, Tensor};

use crate::{
    Error, Result,
    kernels::{Call, Grid, room},
    layers::{Linear, Norm, fetch},
    voxels::{Conv, Voxel, neighbour_tensor},
    weights::Weights,
};

/// Numbers for each voxel that goes in.
pub const CHANNELS: usize = 32;

/// Channels on each level.
const WIDTHS: [usize; 5] = [1024, 512, 256, 128, 64];
/// Blocks on each level before it is split.
const BLOCKS: [usize; 4] = [4, 16, 8, 4];

/// How the latents that a flow network makes are normalised.
pub struct Scale {
    mean: [f32; CHANNELS],
    spread: [f32; CHANNELS],
}

/// Of shapes.
pub const SHAPE: Scale = Scale {
    mean: [
        0.781296, 0.018091, -0.495192, -0.558457, 1.06053, 0.093252, 1.518149, -0.933218, -0.732996,
        2.604095, -0.118341, -2.143904, 0.495076, -2.179512, -2.130751, -0.996944, 0.261421, -2.217463,
        1.260067, -0.150213, 3.790713, 1.481266, -1.046058, -1.523667, -0.059621, 2.22078, 1.621212, 0.87723,
        0.567247, -3.175944, -3.186688, 1.578665,
    ],
    spread: [
        5.972266, 4.706852, 5.44501, 5.209927, 5.32022, 4.547237, 5.020802, 5.444004, 5.226681, 5.683095,
        4.831436, 5.286469, 5.652043, 5.367606, 5.525084, 4.730578, 4.805265, 5.124013, 5.530808, 5.619001,
        5.10393, 5.41767, 5.269677, 5.547194, 5.634698, 5.235274, 6.110351, 5.511298, 6.237273, 4.879207,
        5.347008, 5.405691,
    ],
};

/// Of colours.
pub const COLORS: Scale = Scale {
    mean: [
        3.501659, 2.212398, 2.226094, 0.251093, -0.026248, -0.687364, 0.439898, -0.928075, 0.029398,
        -0.339596, -0.869527, 1.038479, -0.972385, 0.126042, -1.129303, 0.455149, -1.209521, 2.069067,
        0.544735, 2.569128, -0.323407, 2.293, -1.925608, -1.217717, 1.213905, 0.971588, -0.023631, 0.10675,
        2.021786, 0.250524, -0.662387, -0.768862,
    ],
    spread: [
        2.665652, 2.743913, 2.765121, 2.595319, 3.037293, 2.291316, 2.144656, 2.911822, 2.969419, 2.501689,
        2.154811, 3.163343, 2.621215, 2.381943, 3.186697, 3.021588, 2.295916, 3.234985, 3.233086, 2.26014,
        2.874801, 2.810596, 3.29272, 2.674999, 2.680878, 2.372054, 2.451546, 2.353556, 2.995195, 2.379849,
        2.786195, 2.77519,
    ],
};

impl Scale {
    /// From the result of the flow network to what the decoder reads.
    pub fn denormalise(&self, latent: &[f32]) -> Vec<f32> {
        let real = |(i, v): (usize, &f32)| v * self.spread[i % CHANNELS] + self.mean[i % CHANNELS];
        latent.iter().enumerate().map(real).collect()
    }

    /// The way back from [`Self::denormalise`].
    pub fn normalise(&self, latent: &[f32]) -> Vec<f64> {
        let normal =
            |(i, v): (usize, &f32)| (f64::from(*v) - f64::from(self.mean[i])) / f64::from(self.spread[i]);
        latent
            .as_chunks::<CHANNELS>()
            .0
            .iter()
            .flat_map(|voxel| voxel.iter().enumerate().map(normal))
            .collect()
    }
}

/// The voxels that the shape decoder has split one level into.
pub struct Children {
    /// Their places, in the order of their parents.
    pub voxels: Vec<Voxel>,
    /// For each of them parent * 8 + child. Bit 0 of the child is a step along the first axis, bit 1 along the second, bit
    /// 2 along the third.
    ids: Vec<u32>,
}

/// The decoder for the shape, loaded.
pub struct ShapeDecoder {
    network: Decoder,
    /// Says on each level which children a voxel gets.
    which: Vec<Linear>,
}

impl ShapeDecoder {
    /// Reads the file `shape_dec_next_dc_f16c32_fp16`. `kind`: `F16` as the original, or `F32` to test the port itself.
    pub fn load(file: &Weights, kind: DType, device: &Device) -> Result<Self> {
        let which =
            |i: usize| Linear::load(file, &format!("blocks.{i}.{}.to_subdiv", BLOCKS[i]), kind, device);
        Ok(Self {
            network: Decoder::load(file, kind, device)?,
            which: (0..4).map(which).collect::<Result<_>>()?,
        })
    }

    /// Voxels and their latents (32 numbers each) -> the children on all levels, and for each of the last ones 7 numbers,
    /// see [`crate::surface`].
    pub fn decode(&self, voxels: &[Voxel], latent: &[f32]) -> Result<(Vec<Children>, Vec<f32>)> {
        let mut x = self.network.start(latent)?;
        let mut levels: Vec<Children> = vec![];
        for (level, which) in self.network.levels.iter().zip(&self.which) {
            let voxels = levels.last().map_or(voxels, |parents| &parents.voxels);
            let table = neighbour_tensor(voxels, x.device())?;
            x = level.blocks(x, &table)?;
            let children = grow(voxels, &fetch(&which.forward(&x)?, "shape decoder")?)?;
            x = level.split.forward(x, table, &children)?;
            levels.push(children);
        }
        Ok((levels, self.network.last(&x)?))
    }

    /// Only the fine voxels, which tell the next stage where it has to work.
    pub fn refine(&self, mut voxels: Vec<Voxel>, latent: &[f32]) -> Result<Vec<Voxel>> {
        let mut x = self.network.start(latent)?;
        for (i, (level, which)) in self.network.levels.iter().zip(&self.which).enumerate() {
            let table = neighbour_tensor(&voxels, x.device())?;
            x = level.blocks(x, &table)?;
            let children = grow(&voxels, &fetch(&which.forward(&x)?, "shape decoder")?)?;
            if i < 3 {
                x = level.split.forward(x, table, &children)?;
            }
            voxels = children.voxels;
        }
        Ok(voxels)
    }
}

/// The decoder for the colours, loaded, and the greater part of the one for the shape.
pub struct Decoder {
    input: Linear,
    levels: Vec<Level>,
    last_norm: Norm,
    output: Linear,
    kind: DType,
    device: Device,
}

struct Level {
    blocks: Vec<Block>,
    split: Split,
}

struct Block {
    conv: Conv,
    norm: Norm,
    up: Linear,
    down: Linear,
}

struct Split {
    norm1: Norm,
    conv1: Conv,
    norm2: Norm,
    conv2: Conv,
}

impl Decoder {
    /// Reads the file `tex_dec_next_dc_f16c32_fp16`. `kind`: `F16` as the original, or `F32` to test the port itself.
    pub fn load(file: &Weights, kind: DType, device: &Device) -> Result<Self> {
        let level = |i: usize| -> Result<Level> {
            let name = |j: usize, n: &str| format!("blocks.{i}.{j}.{n}");
            let block = |j: usize| -> Result<Block> {
                Ok(Block {
                    conv: Conv::load(file, &name(j, "conv"), kind, device)?,
                    norm: Norm::load(file, &name(j, "norm"), 1e-6, device)?,
                    up: Linear::load(file, &name(j, "mlp.0"), kind, device)?,
                    down: Linear::load(file, &name(j, "mlp.2"), kind, device)?,
                })
            };
            let j = BLOCKS[i];
            let split = Split {
                norm1: Norm::load(file, &name(j, "norm1"), 1e-6, device)?,
                conv1: Conv::load(file, &name(j, "conv1"), kind, device)?,
                norm2: Norm::plain(WIDTHS[i + 1], 1e-6, device)?,
                conv2: Conv::load(file, &name(j, "conv2"), kind, device)?,
            };
            Ok(Level { blocks: (0..j).map(block).collect::<Result<_>>()?, split })
        };
        Ok(Self {
            input: Linear::load(file, "from_latent", DType::F32, device)?,
            levels: (0..4).map(level).collect::<Result<_>>()?,
            last_norm: Norm::plain(WIDTHS[4], 1e-5, device)?,
            output: Linear::load(file, "output_layer", DType::F32, device)?,
            kind,
            device: device.clone(),
        })
    }

    /// Voxels, the latents of their colours, and the children that the shape decoder has made of the same voxels -> 6 numbers
    /// for each of the last children, see [`crate::color`].
    pub fn follow(&self, voxels: &[Voxel], latent: &[f32], levels: &[Children]) -> Result<Vec<f32>> {
        let mut x = self.start(latent)?;
        let parents = [voxels].into_iter().chain(levels.iter().map(|children| &*children.voxels));
        for ((level, children), voxels) in self.levels.iter().zip(levels).zip(parents) {
            let table = neighbour_tensor(voxels, &self.device)?;
            x = level.blocks(x, &table)?;
            x = level.split.forward(x, table, children)?;
        }
        self.last(&x)
    }

    /// The latents as the first level wants them.
    fn start(&self, latent: &[f32]) -> Result<Tensor> {
        let latent = Tensor::from_slice(latent, ((), CHANNELS), &self.device)?;
        Ok(self.input.forward(&latent)?.to_dtype(self.kind)?)
    }

    /// The 6 or 7 numbers of every voxel.
    fn last(&self, x: &Tensor) -> Result<Vec<f32>> {
        let n = x.dim(0)?;
        let mut out = Vec::with_capacity(n * 7);
        free(x)?;
        for from in (0..n).step_by(ROWS) {
            let piece = x.narrow(0, from, ROWS.min(n - from))?.to_dtype(DType::F32)?;
            out.extend(fetch(&self.output.forward(&self.last_norm.forward(&piece)?)?, "decoder")?);
        }
        Ok(out)
    }
}

impl Level {
    /// Everything before the split.
    fn blocks(&self, mut x: Tensor, table: &Tensor) -> Result<Tensor> {
        free(&x)?;
        for block in &self.blocks {
            x = block.forward(&x, table)?;
        }
        Ok(x)
    }
}

impl Block {
    fn forward(&self, x: &Tensor, table: &Tensor) -> Result<Tensor> {
        let mut h = self.conv.forward(x, table)?;
        free(x)?;
        h = self.norm.forward(&h)?;
        free(x)?;
        in_pieces(x, |from, count| {
            let wide = self.up.forward(&h.narrow(0, from, count)?)?.silu()?;
            self.down.add_to(&x.narrow(0, from, count)?, &wide)
        })
    }
}

impl Split {
    /// Every voxel becomes its children.
    fn forward(&self, mut x: Tensor, table: Tensor, children: &Children) -> Result<Tensor> {
        let ids = Tensor::from_slice(&children.ids, children.ids.len(), x.device())?;
        let mut h =
            in_pieces(&x, |from, count| Ok(self.norm1.forward(&x.narrow(0, from, count)?)?.silu()?))?;
        h = self.conv1.forward(&h, &table)?;
        drop(table);
        free(&x)?;
        h = share_out(&h, &ids, 1)?;
        free(&x)?;
        x = share_out(&x, &ids, 4)?;
        free(&x)?;
        h = in_pieces(&h, |from, count| Ok(self.norm2.forward(&h.narrow(0, from, count)?)?.silu()?))?;
        let table = neighbour_tensor(&children.voxels, x.device())?;
        h = self.conv2.forward(&h, &table)?;
        drop(table);
        free(&x)?;
        in_pieces(&x, |from, count| Ok((h.narrow(0, from, count)? + x.narrow(0, from, count)?)?))
    }
}

/// Rows that [`in_pieces`] handles at once.
const ROWS: usize = 1 << 17;

/// A tensor of the shape of `like`, computed a few rows at a time, so that what is made on the way stays small.
/// `piece` gets the first row and their number.
fn in_pieces(like: &Tensor, piece: impl Fn(usize, usize) -> Result<Tensor>) -> Result<Tensor> {
    let n = like.dim(0)?;
    let out = room(like, like.shape())?;
    for from in (0..n).step_by(ROWS) {
        out.slice_set(&piece(from, ROWS.min(n - from))?, 0, from)?;
    }
    free(like)?;
    Ok(out)
}

/// Waits: only then is the memory free that has been dropped.
fn free(x: &Tensor) -> Result<()> {
    Ok(x.device().synchronize()?)
}

/// Each child gets an eighth of its parent's channels, each value `times` times.
fn share_out(x: &Tensor, ids: &Tensor, times: usize) -> Result<Tensor> {
    let (width, count) = (x.dim(1)? / 8, ids.dim(0)?);
    let grid = Grid::Threads([width * times, count], [(width * times).min(64), 8]);
    let call = Call { name: "children", more: &[ids], numbers: [width as u32, times as u32, 0, 0], grid };
    Ok(call.make(x, (count, width * times))?)
}

/// The children that are wanted (more than 0).
pub fn grow(voxels: &[Voxel], wanted: &[f32]) -> Result<Children> {
    let ids: Vec<u32> = (0..wanted.len() as u32).filter(|i| wanted[*i as usize] > 0.).collect();
    if ids.is_empty() {
        return Err(Error::NoShape);
    }
    let child = |i: &u32| {
        let v = voxels[*i as usize / 8];
        [0, 1, 2].map(|axis| 2 * v[axis] + (i >> axis & 1) as i32)
    };
    Ok(Children { voxels: ids.iter().map(child).collect(), ids })
}

/// The voxels at 64^3 in which the fine voxels at 512^3 lie, in order of their place.
pub fn coarsen(voxels: &[Voxel]) -> Vec<Voxel> {
    let mut coarse: Vec<Voxel> = voxels.iter().map(|v| v.map(|a| a / 8)).collect();
    coarse.sort_unstable();
    coarse.dedup();
    coarse
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_numbers_lead_back_to_normalised_ones() {
        let normal: Vec<f32> = (0..2 * CHANNELS).map(|i| (i as f32).sin()).collect();
        for scale in [SHAPE, COLORS] {
            let back = scale.normalise(&scale.denormalise(&normal));
            assert!(back.iter().zip(&normal).all(|(back, normal)| (back - f64::from(*normal)).abs() < 1e-5));
        }
    }

    #[test]
    fn children_stand_in_order() {
        let mut wanted = [-1.; 16];
        wanted[1] = 1.; // first voxel, one step along x
        wanted[8 + 6] = 1.; // second voxel, one step along y and z
        let Children { voxels, ids } = grow(&[[0, 0, 0], [1, 2, 3]], &wanted).unwrap();
        assert_eq!(voxels, [[1, 0, 0], [2, 5, 7]]);
        assert_eq!(ids, [1, 14]);
        assert!(matches!(grow(&[[0, 0, 0]], &[-1.; 8]), Err(Error::NoShape)));
    }

    #[test]
    fn coarse_voxels_are_sorted_and_single() {
        assert_eq!(coarsen(&[[9, 0, 0], [0, 0, 8], [8, 7, 7]]), [[0, 0, 1], [1, 0, 0]]);
    }
}
