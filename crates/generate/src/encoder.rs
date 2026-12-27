//! DINOv3 ViT-L/16: turns the picture into tokens that say what is where. Runs in f32, because one of the
//! register tokens grows beyond what f16 can hold.

use candle_core::{DType, Device, Tensor};
use candle_nn::ops;

use crate::{
    Result,
    layers::{Linear, Norm},
    picture::{Filter, Look},
    weights::Weights,
};

/// How the network wants its pixels.
pub const LOOK: Look =
    Look { filter: Filter::Lanczos, mean: [0.485, 0.456, 0.406], spread: [0.229, 0.224, 0.225] };

const WIDTH: usize = 1024;
const HEADS: usize = 16;
const HEAD: usize = 64;
const PATCH: usize = 16;
/// The tokens in front of the patches: one for the class, four registers.
const EXTRA: usize = 5;

/// The network, loaded.
pub struct Encoder {
    extra: Tensor,
    patches: Linear,
    layers: Vec<Layer>,
    last_norm: Norm,
    device: Device,
}

struct Layer {
    norm1: Norm,
    query: Linear,
    key: Linear,
    value: Linear,
    out: Linear,
    scale1: Tensor,
    norm2: Norm,
    up: Linear,
    down: Linear,
    scale2: Tensor,
}

impl Encoder {
    /// Reads the weights in the layout of timm.
    pub fn load(file: &Weights, device: &Device) -> Result<Self> {
        let get = |n: &str| file.get(n, device);
        let class = get("cls_token")?.reshape((1, WIDTH))?;
        let registers = get("reg_token")?.reshape((EXTRA - 1, WIDTH))?;
        let layers = (0..24)
            .map(|i| {
                let linear = |n: &str| Linear::load(file, &format!("blocks.{i}.{n}"), DType::F32, device);
                let norm = |n: &str| Norm::load(file, &format!("blocks.{i}.{n}"), 1e-5, device);
                let [query, key, value] = linear("attn.qkv")?.split()?;
                Ok(Layer {
                    norm1: norm("norm1")?,
                    query,
                    key,
                    value,
                    out: linear("attn.proj")?,
                    scale1: get(&format!("blocks.{i}.gamma_1"))?,
                    norm2: norm("norm2")?,
                    up: linear("mlp.fc1")?,
                    down: linear("mlp.fc2")?,
                    scale2: get(&format!("blocks.{i}.gamma_2"))?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            extra: Tensor::cat(&[class, registers], 0)?,
            patches: Linear::load_patches(file, "patch_embed.proj", device)?,
            layers,
            // the original leaves out the network's own last norm and uses one without weights
            last_norm: Norm::plain(WIDTH, 1e-5, device)?,
            device: device.clone(),
        })
    }

    /// Pixels [3, size, size] -> tokens [5 + (size / 16)^2, 1024]
    pub fn forward(&self, pixels: &[f32], size: usize) -> Result<Tensor> {
        let side = size / PATCH;
        let patches = Tensor::from_vec(cut(pixels, size), (side * side, 3 * PATCH * PATCH), &self.device)?;
        let mut x = Tensor::cat(&[&self.extra, &self.patches.forward(&patches)?], 0)?;
        let (cos, sin) = places(side, &self.device)?;
        for layer in &self.layers {
            x = layer.forward(&x, &cos, &sin)?;
        }
        self.last_norm.forward(&x)
    }
}

impl Layer {
    fn forward(&self, x: &Tensor, cos: &Tensor, sin: &Tensor) -> Result<Tensor> {
        let h = self.attention(&self.norm1.forward(x)?, cos, sin)?;
        let x = (x + h.broadcast_mul(&self.scale1)?)?;
        let h = self.up.forward(&self.norm2.forward(&x)?)?.gelu_erf()?;
        Ok((x + self.down.forward(&h)?.broadcast_mul(&self.scale2)?)?)
    }

    fn attention(&self, x: &Tensor, cos: &Tensor, sin: &Tensor) -> Result<Tensor> {
        let n = x.dim(0)?;
        let heads = |l: &Linear| -> Result<Tensor> {
            Ok(l.forward(x)?.reshape((1, n, HEADS, HEAD))?.transpose(1, 2)?.contiguous()?)
        };
        let q = turn(&heads(&self.query)?, cos, sin)?;
        let k = turn(&heads(&self.key)?, cos, sin)?;
        let y = ops::sdpa(&q, &k, &heads(&self.value)?, None, false, 1. / (HEAD as f32).sqrt(), 1.)?;
        self.out.forward(&y.transpose(1, 2)?.contiguous()?.reshape((n, WIDTH))?)
    }
}

/// Rotary embedding: the second half of the channels are the partners of the first half.
fn turn(x: &Tensor, cos: &Tensor, sin: &Tensor) -> Result<Tensor> {
    let half = HEAD / 2;
    let partner = Tensor::cat(&[x.narrow(3, half, half)?.neg()?, x.narrow(3, 0, half)?], 3)?;
    Ok((x.broadcast_mul(cos)? + partner.broadcast_mul(sin)?)?)
}

/// Cosine and sine for every token [n, 64]: angles from the place of the patch. The extra tokens don't turn.
fn places(side: usize, device: &Device) -> Result<(Tensor, Tensor)> {
    let speeds: Vec<f32> = (0..16).map(|i| 1. / 100f32.powf(i as f32 / 16.)).collect();
    let at = |i: usize| 2. * ((i as f32 + 0.5) / side as f32) - 1.;
    let mut angles = vec![0f32; EXTRA * HEAD];
    for i in 0..side * side {
        let turn = |p: f32| speeds.iter().map(move |s| 2. * std::f32::consts::PI * p * s);
        let half: Vec<f32> = turn(at(i / side)).chain(turn(at(i % side))).collect();
        angles.extend_from_slice(&half);
        angles.extend_from_slice(&half);
    }
    let shape = (EXTRA + side * side, HEAD);
    let table = |f: fn(f32) -> f32| Tensor::from_vec(angles.iter().map(|a| f(*a)).collect(), shape, device);
    Ok((table(f32::cos)?, table(f32::sin)?))
}

/// The picture as rows of patches of 16 x 16 pixels; in a patch first all reds, row by row.
pub fn cut(pixels: &[f32], size: usize) -> Vec<f32> {
    let side = size / PATCH;
    let mut out = Vec::with_capacity(pixels.len());
    for i in 0..side * side {
        for k in 0..3 * PATCH {
            let (colour, y) = (k / PATCH, i / side * PATCH + k % PATCH);
            let from = (colour * size + y) * size + i % side * PATCH;
            out.extend_from_slice(&pixels[from..from + PATCH]);
        }
    }
    out
}
