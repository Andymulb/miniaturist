//! What is in the files with the weights.

use std::{
    fmt::Display,
    fs::{self, File},
    io,
    os::unix::fs::FileExt,
    path::Path,
};

use candle_core::{DType, Device, Tensor};
use safetensors::tensor::{Dtype, Metadata};
use sha2::{Digest, Sha256};

use crate::{
    Error, Result,
    files::{Files, ModelFile},
};

impl Files {
    pub(crate) fn open(&self, file: &ModelFile) -> Result<Weights> {
        Weights::open(&self.path(file))
    }

    /// Reads a small file whole and fails if a single byte of it is wrong. The weights come from the very bytes that
    /// were checked.
    pub(crate) fn open_checked(&self, file: &ModelFile) -> Result<Weights> {
        let bytes = fs::read(self.path(file)).map_err(|e| Error::File(file.name.into(), e.to_string()))?;
        file.compare(Sha256::new_with_prefix(&bytes))?;
        Weights::from(Source::Memory(bytes), file.name.into())
    }
}

/// Where the bytes of a file come from.
enum Source {
    File(File),
    Memory(Vec<u8>),
}

impl Source {
    fn len(&self) -> io::Result<u64> {
        match self {
            Self::File(file) => Ok(file.metadata()?.len()),
            Self::Memory(bytes) => Ok(bytes.len() as u64),
        }
    }

    fn read_exact_at(&self, into: &mut [u8], at: u64) -> io::Result<()> {
        match self {
            Self::File(file) => file.read_exact_at(into, at),
            Self::Memory(bytes) => {
                let from = bytes.get(at as usize..).and_then(|rest| rest.get(..into.len()));
                into.copy_from_slice(from.ok_or(io::ErrorKind::UnexpectedEof)?);
                Ok(())
            }
        }
    }
}

/// An open file with weights. Reads single tensors, so that a network never lies in memory twice.
pub(crate) struct Weights {
    source: Source,
    name: String,
    list: Metadata,
    start: u64,
}

impl Weights {
    /// Reads the list of tensors, not the tensors.
    pub fn open(path: &Path) -> Result<Self> {
        let name = path.display().to_string();
        match File::open(path) {
            Ok(file) => Self::from(Source::File(file), name),
            Err(e) => Err(Error::File(name, e.to_string())),
        }
    }

    fn from(source: Source, name: String) -> Result<Self> {
        let bad = |e: &dyn Display| Error::File(name.clone(), e.to_string());
        let mut size = [0; 8];
        source.read_exact_at(&mut size, 0).map_err(|e| bad(&e))?;
        let size = u64::from_le_bytes(size);
        if size > 100_000_000 {
            return Err(bad(&"not a safetensors file"));
        }
        let mut header = vec![0; size as usize];
        source.read_exact_at(&mut header, 8).map_err(|e| bad(&e))?;
        let list: Metadata = serde_json::from_slice(&header).map_err(|e| bad(&e))?;
        let start = 8 + size;
        if source.len().map_err(|e| bad(&e))? != start + list.data_len() as u64 {
            return Err(bad(&"it isn't complete"));
        }
        Ok(Self { source, name, list, start })
    }

    /// One tensor in the type it is stored in.
    pub fn get(&self, tensor: &str, device: &Device) -> Result<Tensor> {
        let bad = |e: String| Error::File(self.name.clone(), format!("{tensor}: {e}"));
        let info = self.list.info(tensor).ok_or_else(|| bad("missing".into()))?;
        let kind = match info.dtype {
            Dtype::F32 => DType::F32,
            Dtype::F16 => DType::F16,
            Dtype::BF16 => DType::BF16,
            Dtype::I32 => DType::I32,
            Dtype::U8 => DType::U8,
            other => return Err(bad(format!("unknown type {other:?}"))),
        };
        let (from, to) = info.data_offsets;
        let mut bytes = vec![0; to - from];
        self.source.read_exact_at(&mut bytes, self.start + from as u64).map_err(|e| bad(e.to_string()))?;
        Ok(Tensor::from_raw_buffer(&bytes, kind, &info.shape, device)?)
    }

    /// One tensor in another type.
    pub fn get_as(&self, tensor: &str, kind: DType, device: &Device) -> Result<Tensor> {
        Ok(self.get(tensor, device)?.to_dtype(kind)?)
    }

    /// Whether the file has this tensor.
    pub fn has(&self, tensor: &str) -> bool {
        self.list.info(tensor).is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_tensor_is_read_or_the_file_is_named() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("small.safetensors");
        let header = r#"{"a":{"dtype":"F32","shape":[2],"data_offsets":[0,8]}}"#;
        let numbers = [1.5f32, -2.].map(f32::to_le_bytes);
        let whole =
            [&(header.len() as u64).to_le_bytes(), header.as_bytes(), numbers.as_flattened()].concat();
        fs::write(&path, &whole).unwrap();
        let file = Weights::open(&path).unwrap();
        assert_eq!(file.get("a", &Device::Cpu).unwrap().to_vec1::<f32>().unwrap(), [1.5, -2.]);
        assert!(file.has("a") && !file.has("b"));
        assert!(
            file.get("b", &Device::Cpu).unwrap_err().to_string().ends_with("small.safetensors: b: missing")
        );

        for damaged in [&whole[..whole.len() - 1], &whole[..20], b"<!doctype html>"] {
            fs::write(&path, damaged).unwrap();
            assert!(Weights::open(&path).is_err());
        }
    }
}
