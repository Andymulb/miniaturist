//! The picture check: a small network by Marqo, a ViT-Ti/16 for 384 x 384 pixels, says whether a picture shows nudity.
//! It is one layer of protection and misses some pictures. Nothing is stored or reported, not even how sure it was.
//!
//! It looks at the subject alone, the same square that the figure is made from: what surrounds the subject in the photo
//! doesn't become part of the figure, would make the subject smaller, and is missing if somebody brings a cut-out. The
//! ground is middle grey, which is zero for this network. On black, as the other networks want it, ordinary photos
//! got lower values than with their own background, and a check must not err to that side.

use candle_core::{D, DType, Device, Tensor};
use candle_nn::ops;
use image::RgbaImage;

use crate::{
    Result,
    encoder::cut,
    files::Files,
    layers::{Linear, Norm, fetch},
    picture::{self, Filter, Look},
    weights::Weights,
};

const SIZE: usize = 384;
const WIDTH: usize = 192;
const HEADS: usize = 3;
const HEAD: usize = 64;
const LAYERS: usize = 12;
const GROUND: u8 = 128;
const LOOK: Look = Look { filter: Filter::Bicubic, mean: [0.5; 3], spread: [0.5; 3] };

/// From this probability on, a picture is refused. By the charts on the model's page, this limit misses about 2 % of
/// 10,000 nude or sexual pictures and refuses about 2 % of 10,000 others. A lower one would miss few less, and nobody
/// can overrule a wrong refusal.
const LIMIT: f32 = 0.5;

/// Whether no figure may be made of this subject. With other weights than the right ones, the check would be switched off,
/// so then there is no answer and no model.
pub fn refused(files: &Files, subject: &RgbaImage, device: &Device) -> Result<bool> {
    Ok(probability(&files.open_checked(&files.picture_check)?, subject, device)? >= LIMIT)
}

/// How sure the network is that it sees nudity, from 0 to 1.
pub fn probability(file: &Weights, subject: &RgbaImage, device: &Device) -> Result<f32> {
    let pixels = picture::pixels(&picture::on(subject, GROUND), SIZE as u32, &LOOK);
    let patches = Tensor::from_vec(cut(&pixels, SIZE), ((), 3 * 16 * 16), device)?;
    let class = file.get("cls_token", device)?.reshape((1, WIDTH))?;
    let patches = Linear::load_patches(file, "patch_embed.proj", device)?.forward(&patches)?;
    let mut x = (Tensor::cat(&[class, patches], 0)? + file.get("pos_embed", device)?.squeeze(0)?)?;
    for i in 0..LAYERS {
        x = layer(file, &format!("blocks.{i}"), &x)?;
    }
    let class = Norm::load(file, "norm", 1e-6, device)?.forward(&x)?.narrow(0, 0, 1)?;
    let head = Linear::load(file, "head", DType::F32, device)?;
    // the first of the two results is nudity
    Ok(fetch(&ops::softmax(&head.forward(&class)?, D::Minus1)?, "picture check")?[0])
}

fn layer(file: &Weights, name: &str, x: &Tensor) -> Result<Tensor> {
    let linear = |n: &str| Linear::load(file, &format!("{name}.{n}"), DType::F32, x.device());
    let norm = |n: &str| Norm::load(file, &format!("{name}.{n}"), 1e-6, x.device());
    let n = x.dim(0)?;
    let all = linear("attn.qkv")?.forward(&norm("norm1")?.forward(x)?)?;
    let part = |i: usize| -> Result<Tensor> {
        let part = all.narrow(1, i * WIDTH, WIDTH)?.reshape((1, n, HEADS, HEAD))?;
        Ok(part.transpose(1, 2)?.contiguous()?)
    };
    let h = ops::sdpa(&part(0)?, &part(1)?, &part(2)?, None, false, 1. / (HEAD as f32).sqrt(), 1.)?;
    let x = (x + linear("attn.proj")?.forward(&h.transpose(1, 2)?.contiguous()?.reshape((n, WIDTH))?)?)?;
    let h = linear("mlp.fc1")?.forward(&norm("norm2")?.forward(&x)?)?.gelu_erf()?;
    Ok((&x + linear("mlp.fc2")?.forward(&h)?)?)
}
