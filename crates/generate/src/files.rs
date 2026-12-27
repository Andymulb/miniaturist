//! The files with the weights of the AI model: which there are, and whether they are right.

use std::{
    fmt::Display,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::{Error, Result};

/// One file of the AI model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// Its name in the folder of the AI model.
    pub name: &'static str,
    /// Where it comes from: always the same version, without an account.
    pub url: &'static str,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256 as hexadecimal digits.
    pub sha256: &'static str,
}

/// An address on Hugging Face: repository, commit, path.
macro_rules! hugging_face {
    ($repository:literal, $commit:literal, $path:literal) => {
        concat!("https://huggingface.co/", $repository, "/resolve/", $commit, "/", $path)
    };
}
macro_rules! trellis2 {
    ($path:literal) => {
        hugging_face!("microsoft/TRELLIS.2-4B", "af44b45f2e35a493886929c6d786e563ec68364d", $path)
    };
}

/// DINOv3 ViT-L by Meta in the layout of timm. DINOv3 License.
pub(crate) const IMAGE_ENCODER: ModelFile = ModelFile {
    name: "vit_large_patch16_dinov3.safetensors",
    url: hugging_face!(
        "timm/vit_large_patch16_dinov3.lvd1689m",
        "30c1109559f65dea34316b0d4842d35c5771fe11",
        "model.safetensors"
    ),
    size: 1_212_347_640,
    sha256: "45172f209c9583c40538afc26b60a07033e6fcc2e8c30228338e6b2e932e7941",
};
/// MIT, like all files below up to the decoder of the colours.
pub(crate) const STRUCTURE_FLOW: ModelFile = ModelFile {
    name: "ss_flow_img_dit_1_3B_64_bf16.safetensors",
    url: trellis2!("ckpts/ss_flow_img_dit_1_3B_64_bf16.safetensors"),
    size: 2_584_426_920,
    sha256: "ca01377c485bec418076d38ee80166d32dc776d744f2553b835cba1e97a7abf6",
};
pub(crate) const STRUCTURE_DECODER: ModelFile = ModelFile {
    name: "ss_dec_conv3d_16l8_fp16.safetensors",
    url: hugging_face!(
        "microsoft/TRELLIS-image-large",
        "25e0d31ffbebe4b5a97464dd851910efc3002d96",
        "ckpts/ss_dec_conv3d_16l8_fp16.safetensors"
    ),
    size: 147_591_972,
    sha256: "1c76d4a40519aa2d711cc263a8404105231ac26db31d946bed48b84fee79009a",
};
pub(crate) const SHAPE_FLOW_512: ModelFile = ModelFile {
    name: "slat_flow_img2shape_dit_1_3B_512_bf16.safetensors",
    url: trellis2!("ckpts/slat_flow_img2shape_dit_1_3B_512_bf16.safetensors"),
    size: 2_584_574_424,
    sha256: "ec5e0917ef9b7e25ad51dffc7d19687a42019871f94239f2fa7f86264c55b70f",
};
pub(crate) const SHAPE_FLOW_1024: ModelFile = ModelFile {
    name: "slat_flow_img2shape_dit_1_3B_1024_bf16.safetensors",
    url: trellis2!("ckpts/slat_flow_img2shape_dit_1_3B_1024_bf16.safetensors"),
    size: 2_584_574_424,
    sha256: "07cd0596f634c5adc1890023d16023afc5eed02fb84b22bb23aff5bf0030fbbd",
};
pub(crate) const SHAPE_DECODER: ModelFile = ModelFile {
    name: "shape_dec_next_dc_f16c32_fp16.safetensors",
    url: trellis2!("ckpts/shape_dec_next_dc_f16c32_fp16.safetensors"),
    size: 948_490_494,
    sha256: "e3b718d3e43e4f8780e9a24ac6fff231811a67e3b058e336e10fe654c911d581",
};
pub(crate) const COLOR_FLOW: ModelFile = ModelFile {
    name: "slat_flow_imgshape2tex_dit_1_3B_1024_bf16.safetensors",
    url: trellis2!("ckpts/slat_flow_imgshape2tex_dit_1_3B_1024_bf16.safetensors"),
    size: 2_584_672_728,
    sha256: "580401269059a339b8318ab9ced459a13ba63391721c83a6c383198c29e77686",
};
pub(crate) const COLOR_DECODER: ModelFile = ModelFile {
    name: "tex_dec_next_dc_f16c32_fp16.safetensors",
    url: trellis2!("ckpts/tex_dec_next_dc_f16c32_fp16.safetensors"),
    size: 948_458_812,
    sha256: "97ea69addea2ecd9312910f5f548234665eef51c088386180b7cd5b258645e3c",
};
/// The picture check by Marqo, 22 MB. Apache-2.0.
pub(crate) const PICTURE_CHECK: ModelFile = ModelFile {
    name: "nsfw-image-detection-384.safetensors",
    url: hugging_face!(
        "Marqo/nsfw-image-detection-384",
        "0c26ec22111b83f106d72a55f611ec35962bcb65",
        "model.safetensors"
    ),
    size: 22_404_720,
    sha256: "6bf2e0f64a1d20169736c2836e3a787b12379fdc08ba87f7d94a7a3d58eeefce",
};

/// Everything that makes a 3D model, about 10 GB.
pub const MODEL: [ModelFile; 7] = [
    IMAGE_ENCODER,
    STRUCTURE_FLOW,
    STRUCTURE_DECODER,
    SHAPE_FLOW_512,
    SHAPE_FLOW_1024,
    SHAPE_DECODER,
    PICTURE_CHECK,
];

/// What colours need besides, 3.5 GB.
pub const COLOR_MODEL: [ModelFile; 2] = [COLOR_FLOW, COLOR_DECODER];

impl ModelFile {
    /// Whether the file lies in this folder in its full length.
    pub fn is_in(&self, folder: &Path) -> bool {
        folder.join(self.name).metadata().is_ok_and(|info| info.is_file() && info.len() == self.size)
    }

    /// Reads the whole file and says whether it is the right one. For a file that was just loaded; it takes seconds.
    pub fn check(&self, file: &Path) -> Result<()> {
        let bad = |e: &dyn Display| Error::File(self.name.into(), e.to_string());
        let mut file = File::open(file).map_err(|e| bad(&e))?;
        let (mut sum, mut piece) = (Sha256::new(), vec![0; 1 << 20]);
        loop {
            match file.read(&mut piece).map_err(|e| bad(&e))? {
                0 => break,
                count => sum.update(&piece[..count]),
            }
        }
        self.compare(sum)
    }

    /// Fails if this isn't the checksum of the right file.
    pub(crate) fn compare(&self, sum: Sha256) -> Result<()> {
        let sum: String = sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if sum == self.sha256 {
            return Ok(());
        }
        Err(Error::File(self.name.into(), "it is damaged or another version".into()))
    }
}

/// The folder with the files of [`MODEL`] and, for colours, of [`COLOR_MODEL`].
pub struct Files {
    folder: PathBuf,
    /// Always [`PICTURE_CHECK`], except in tests, which make up a small network.
    #[cfg_attr(not(target_os = "macos"), expect(dead_code))]
    pub(crate) picture_check: ModelFile,
}

impl Files {
    /// Nothing is read yet.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), picture_check: PICTURE_CHECK }
    }

    /// Where a file is or belongs.
    pub fn path(&self, file: &ModelFile) -> PathBuf {
        self.folder.join(file.name)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_file_is_right_or_not() {
        let folder = tempfile::tempdir().unwrap();
        let files = Files::new(folder.path());
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let file = ModelFile { sha256: abc, size: 3, ..IMAGE_ENCODER };
        assert!(file.check(&files.path(&file)).is_err());
        assert!(!file.is_in(folder.path()));
        fs::write(files.path(&file), "abc").unwrap();
        assert!(file.check(&files.path(&file)).is_ok());
        assert!(file.is_in(folder.path()) && !IMAGE_ENCODER.is_in(folder.path()));
        assert!(IMAGE_ENCODER.check(&files.path(&file)).is_err());
    }
}
