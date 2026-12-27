//! The flow transformer. One design for four networks: structure, shape at 512, shape at 1024, colours.
//! 30 blocks, width 1536, 12 heads of 128. The light steps run in our own kernels.

use candle_core::{DType, Device, Tensor};
use candle_nn::ops;

use crate::{
    Result,
    kernels::{Call, Grid},
    layers::{Linear, Norm, norm, residual},
    voxels::Voxel,
    weights::Weights,
};

const WIDTH: usize = 1536;
const HEADS: usize = 12;
const HEAD: usize = 128;

/// The network, loaded.
pub struct Flow {
    time: [Linear; 2],
    modulation: Linear,
    input: Linear,
    blocks: Vec<Block>,
    last_norm: Norm,
    output: Linear,
    kind: DType,
    device: Device,
}

struct Block {
    qkv: Linear,
    qk_gamma: Tensor,
    self_out: Linear,
    query: Linear,
    query_gamma: Tensor,
    key_value: Linear,
    key_gamma: Tensor,
    cross_out: Linear,
    cross_norm: Norm,
    up: Linear,
    down: Linear,
    /// Shift, scale and gate for the self-attention, then for the last part, [6 * 1536]
    modulation: Tensor,
}

impl Flow {
    /// `kind` is the type the blocks compute in: `BF16` as the original, or `F32` to test the port itself.
    pub fn load(file: &Weights, kind: DType, device: &Device) -> Result<Self> {
        let outer = |n: &str| Linear::load(file, n, DType::F32, device);
        let blocks = (0..30).map(|i| Block::load(file, i, kind, device)).collect::<Result<_>>()?;
        Ok(Self {
            time: [outer("t_embedder.mlp.0")?, outer("t_embedder.mlp.2")?],
            modulation: outer("adaLN_modulation.1")?,
            input: outer("input_layer")?,
            blocks,
            last_norm: Norm::plain(WIDTH, 1e-5, device)?,
            output: outer("out_layer")?,
            kind,
            device: device.clone(),
        })
    }

    /// One pass: state `x` [n, channels], for colours with the shape beside it, at time `t` (1 = noise, 0 = done), the picture's `tokens` [m, 1024] and
    /// the table of [`places`] -> direction [n, channels]. All in f32.
    pub fn forward(&self, x: &Tensor, t: f64, tokens: &Tensor, places: &Tensor) -> Result<Tensor> {
        let modulation = self.modulation(t)?;
        let tokens = tokens.to_dtype(self.kind)?;
        let mut h = self.input.forward(x)?.to_dtype(self.kind)?;
        for block in &self.blocks {
            h = block.forward(&h, &modulation, &tokens, places)?;
        }
        self.output.forward(&self.last_norm.forward(&h.to_dtype(DType::F32)?)?)
    }

    /// What the time says to all blocks, [6 * 1536] in f32.
    fn modulation(&self, t: f64) -> Result<Tensor> {
        let t = (1000. * t) as f32;
        let angle = |i: usize| t * (-(10_000f64.ln() as f32) * i as f32 / 128.).exp();
        let waves: Vec<f32> =
            (0..128).map(|i| angle(i).cos()).chain((0..128).map(|i| angle(i).sin())).collect();
        let waves = Tensor::from_vec(waves, (1, 256), &self.device)?;
        let time = self.time[1].forward(&self.time[0].forward(&waves)?.silu()?)?;
        // rounded like in the original, then used in f32
        let all = self.modulation.forward(&time.silu()?)?.to_dtype(self.kind)?;
        Ok(all.to_dtype(DType::F32)?.flatten_all()?)
    }
}

impl Block {
    fn load(file: &Weights, i: usize, kind: DType, device: &Device) -> Result<Self> {
        let linear = |n: &str| Linear::load(file, &format!("blocks.{i}.{n}"), kind, device);
        let small = |n: &str| file.get_as(&format!("blocks.{i}.{n}"), DType::F32, device);
        let gamma = |n: &str| -> Result<Tensor> { Ok(small(&format!("{n}_rms_norm.gamma"))?.flatten_all()?) };
        Ok(Self {
            qkv: linear("self_attn.to_qkv")?,
            qk_gamma: Tensor::cat(&[gamma("self_attn.q")?, gamma("self_attn.k")?], 0)?,
            self_out: linear("self_attn.to_out")?,
            query: linear("cross_attn.to_q")?,
            query_gamma: gamma("cross_attn.q")?,
            key_value: linear("cross_attn.to_kv")?,
            key_gamma: gamma("cross_attn.k")?,
            cross_out: linear("cross_attn.to_out")?,
            cross_norm: Norm::load(file, &format!("blocks.{i}.norm2"), 1e-6, device)?,
            up: linear("mlp.mlp.0")?,
            down: linear("mlp.mlp.2")?,
            modulation: small("modulation")?,
        })
    }

    fn forward(&self, x: &Tensor, time: &Tensor, tokens: &Tensor, places: &Tensor) -> Result<Tensor> {
        let m = (time + &self.modulation)?;
        let part = |first: usize, count: usize| m.narrow(0, first * WIDTH, count * WIDTH);

        let h = norm(x, &part(0, 2)?, true, WIDTH, 1e-6)?;
        let qkv = heads(&self.qkv, &h, &self.qk_gamma, 3, 2, Some(places))?;
        let h = self.self_out.product(&attention(&qkv, &qkv.narrow(0, 1, 2)?)?)?;
        drop(qkv);
        let x = self.self_out.finish(h, x, Some(&part(2, 1)?))?;

        let h = self.cross_norm.forward(&x)?;
        let q = heads(&self.query, &h, &self.query_gamma, 1, 1, None)?;
        let kv = heads(&self.key_value, tokens, &self.key_gamma, 2, 1, None)?;
        let h = self.cross_out.product(&attention(&q, &kv)?)?;
        let x = self.cross_out.finish(h, &x, None)?;

        let h = norm(&x, &part(3, 2)?, true, WIDTH, 1e-6)?;
        let h = self.up.product(&h)?;
        let g = h.dim(1)? / 4;
        let grid = Grid::Threads([g, h.dim(0)?], [64, 8]);
        Call { name: "bias_gelu", more: &[self.up.bias()?], numbers: [g as u32, 0, 0, 0], grid }
            .change(&h)?;
        self.down.finish(self.down.product(&h)?, &x, Some(&part(5, 1)?))
    }
}

/// The linear layer `l` on `x`, split into `parts` (query, key, value) of 12 heads, of which the first `normed` get
/// their norm and, with `places`, their rotary embedding: [parts, 12, n, 128]
fn heads(
    l: &Linear,
    x: &Tensor,
    gamma: &Tensor,
    parts: usize,
    normed: usize,
    places: Option<&Tensor>,
) -> Result<Tensor> {
    let n = x.dim(0)?;
    let more = [l.bias()?, gamma, places.unwrap_or(gamma)];
    let numbers = [n as u32, parts as u32, normed as u32, places.is_some() as u32];
    let call = Call { name: "heads", more: &more, numbers, grid: Grid::Groups([parts, n], [32 * HEADS, 1]) };
    Ok(call.make(&l.product(x)?, (parts, HEADS, n, HEAD))?)
}

/// Queries from the first part of `q`, keys and values from the two parts of `kv` -> [n, 1536]
fn attention(q: &Tensor, kv: &Tensor) -> Result<Tensor> {
    let (q, k, v) = (q.narrow(0, 0, 1)?, kv.narrow(0, 0, 1)?, kv.narrow(0, 1, 1)?);
    let y = ops::sdpa(&q, &k, &v, None, false, 1. / (HEAD as f32).sqrt(), 1.)?;
    let n = q.dim(2)?;
    let grid = Grid::Threads([WIDTH / 4, n], [64, 8]);
    Ok(Call { name: "merge", more: &[], numbers: [n as u32, 0, 0, 0], grid }.make(&y, (n, WIDTH))?)
}

impl Linear {
    fn bias(&self) -> Result<&Tensor> {
        Ok(self.bias.as_ref().ok_or_else(|| candle_core::Error::Msg("a layer has no bias".into()))?)
    }

    /// x + gate * (product + bias)
    fn finish(&self, product: Tensor, x: &Tensor, gate: Option<&Tensor>) -> Result<Tensor> {
        residual(&product, x, self.bias()?, gate)?;
        Ok(product)
    }
}

/// Rotary embedding for places in 3D, [n, 32, 4]: cosine and sine of 21 speeds per axis, and one pair that stays.
pub fn places(voxels: &[Voxel], device: &Device) -> Result<Tensor> {
    let speeds: Vec<f32> = (0..21).map(|i| 1. / 10_000f32.powf(i as f32 / 21.)).collect();
    let mut v = Vec::with_capacity(voxels.len() * HEAD);
    for place in voxels {
        for angle in place.iter().flat_map(|a| speeds.iter().map(move |s| *a as f32 * s)) {
            v.extend([angle.cos(), angle.sin()]);
        }
        v.extend([1., 0.]);
    }
    Ok(Tensor::from_vec(v, (voxels.len(), HEAD / 4, 4), device)?)
}
