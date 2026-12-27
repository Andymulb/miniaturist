//! What goes into a model and what comes out of it.

use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// A photo with the outline of its subject as transparency.
pub struct CutOut {
    /// Only what is at least 80 % opaque counts as the subject.
    pub rgba: RgbaImage,
}

/// What [`crate::finish`] needs to go on from a draft. About 0.2 MB.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    /// The number that all randomness came from.
    pub seed: u32,
    /// The places of a grid of 32 x 32 x 32 that the model touches.
    pub voxels: Vec<[u8; 3]>,
    /// What the shape network says about each of these places.
    pub latent: Vec<[f32; 32]>,
}

/// The shape of a finished model as the networks see it.
/// 131 bytes for each voxel, at most about 2 MB in memory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Latent {
    /// The places of a grid of 64 x 64 x 64 that the model touches.
    pub voxels: Vec<[u8; 3]>,
    /// What the shape network says about each of these places.
    pub latent: Vec<[f32; 32]>,
}

/// What a finished model can be made again from, and what [`crate::color`] needs. It is kept in one small file.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    /// The draft that the model was made from.
    pub draft: Draft,
    /// Its shape as the networks see it.
    pub finished: Latent,
}

/// The beginning of a file with an [`Origin`]. The last digit is the version of its layout.
const MAGIC: &[u8; 8] = b"origin 1";

impl Origin {
    /// The content of the file, all numbers little-endian: the seed; then for the draft and for the finished model the
    /// number of voxels, the voxels with 3 bytes each and their latents with 32 numbers each.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = [MAGIC.as_slice(), &self.draft.seed.to_le_bytes()].concat();
        let shapes =
            [(&self.draft.voxels, &self.draft.latent), (&self.finished.voxels, &self.finished.latent)];
        for (voxels, latent) in shapes {
            bytes.extend((voxels.len() as u32).to_le_bytes());
            bytes.extend(voxels.as_flattened());
            bytes.extend(latent.as_flattened().iter().flat_map(|number| number.to_le_bytes()));
        }
        bytes
    }

    /// Reads what [`Self::to_bytes`] has written. `None` if it is damaged.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(MAGIC)?;
        let seed = u32::from_le_bytes(*rest.split_off(..4)?.first_chunk()?);
        let mut shape = || {
            let count = u32::from_le_bytes(*rest.split_off(..4)?.first_chunk()?) as usize;
            let voxels = rest.split_off(..count.checked_mul(3)?)?.as_chunks().0.to_vec();
            let numbers = rest.split_off(..count.checked_mul(32 * 4)?)?.as_chunks().0;
            let numbers: Vec<_> = numbers.iter().map(|number| f32::from_le_bytes(*number)).collect();
            Some((voxels, numbers.as_chunks().0.to_vec()))
        };
        let ((voxels, latent), finished) = (shape()?, shape()?);
        let finished = Latent { voxels: finished.0, latent: finished.1 };
        rest.is_empty().then_some(Self { draft: Draft { seed, voxels, latent }, finished })
    }
}

/// How far the work is. A step is one pass through a large network or something shorter; not all take the same time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Steps that are done.
    pub done: u32,
    /// All steps of this call.
    pub of: u32,
}
