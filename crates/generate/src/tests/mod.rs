//! What needs no weights. The comparison with the original is in `original.rs`.

mod original;

use std::{cell::Cell, collections::HashMap, fs, path::Path};

use candle_core::{DType, Device, Tensor};
use image::{Rgba, RgbaImage};
use sha2::{Digest, Sha256};

use crate::{
    CutOut, Draft, Error, Latent, Origin, Progress, color, draft,
    files::{COLOR_DECODER, COLOR_MODEL, Files, IMAGE_ENCODER, MODEL, PICTURE_CHECK, STRUCTURE_FLOW},
    finish,
};

/// A file for weights with none in it.
const EMPTY: &[u8] = b"\x02\0\0\0\0\0\0\0{}";

/// A small cut-out.
fn spots() -> RgbaImage {
    RgbaImage::from_fn(8, 8, |x, y| Rgba([if x == y && (2..6).contains(&x) { 255 } else { 0 }; 4]))
}

#[test]
fn a_damaged_draft_is_refused() {
    let files = Files::new("nowhere");
    let picture = CutOut { rgba: RgbaImage::new(8, 8) };
    let draft = |voxels: &[[u8; 3]], rows: usize| Draft {
        seed: 1,
        voxels: voxels.to_vec(),
        latent: vec![[0.; 32]; rows],
    };
    for damaged in [draft(&[], 0), draft(&[[1, 2, 3]], 2), draft(&[[1, 2, 32]], 1)] {
        assert!(matches!(finish(&files, &picture, &damaged, &|_| true), Err(Error::Draft)));
    }
    let good = draft(&[[1, 2, 31]], 1);
    assert!(matches!(finish(&files, &picture, &good, &|_| false), Err(Error::Stopped)));
    assert!(matches!(finish(&files, &picture, &good, &|_| true), Err(Error::Empty)));
}

/// A draft and a finished model of one voxel.
fn origin(finished: [u8; 3]) -> Origin {
    let draft = Draft { seed: 1, voxels: vec![[1, 2, 3]], latent: vec![[0.; 32]] };
    Origin { draft, finished: Latent { voxels: vec![finished], latent: vec![[0.; 32]] } }
}

#[test]
fn a_damaged_shape_gets_no_colors() {
    let (files, picture) = (Files::new("nowhere"), CutOut { rgba: RgbaImage::new(8, 8) });
    let mut damaged = [[1, 2, 3], [1, 2, 3], [1, 2, 3], [1, 2, 64]].map(origin);
    damaged[0].finished.voxels.clear();
    damaged[1].finished.latent.clear();
    damaged[2].draft = Draft { seed: 1, voxels: vec![], latent: vec![] };
    for damaged in damaged {
        assert!(matches!(color(&files, &picture, &damaged, 0, &|_| true), Err(Error::Shape)));
    }
    let good = origin([1, 2, 63]);
    assert!(matches!(color(&files, &picture, &good, 0, &|_| false), Err(Error::Stopped)));
    assert!(matches!(color(&files, &picture, &good, 0, &|_| true), Err(Error::Empty)));
}

#[test]
fn an_origin_comes_back_from_its_file_as_it_was() {
    let draft = Draft { seed: 7, voxels: vec![[1, 2, 31]], latent: vec![[0.5; 32]] };
    let finished = Latent { voxels: vec![[1, 2, 63], [4, 5, 6]], latent: vec![[-1.5; 32], [f32::MIN; 32]] };
    let origin = Origin { draft, finished };
    let bytes = origin.to_bytes();
    assert_eq!(bytes.len(), 8 + 4 + 4 + 4 + 3 * (3 + 128));
    assert_eq!(Origin::from_bytes(&bytes), Some(origin));
    for damaged in [&bytes[..bytes.len() - 1], &bytes[..15], b"origin 1", b"", &[&*bytes, &[0]].concat()] {
        assert_eq!(Origin::from_bytes(damaged), None);
    }
}

/// Weights without any knowledge: the picture check answers `head` to every picture. Returns them as the right ones.
fn write_model(folder: &Path, head: [f32; 2]) -> Files {
    for file in MODEL.into_iter().chain(COLOR_MODEL) {
        fs::write(folder.join(file.name), EMPTY).unwrap();
    }
    let zeros = |shape: &[usize]| Tensor::zeros(shape, DType::F32, &Device::Cpu).unwrap();
    let mut weights = HashMap::from([
        ("cls_token".to_string(), zeros(&[1, 1, 192])),
        ("pos_embed".into(), zeros(&[1, 577, 192])),
        ("patch_embed.proj.weight".into(), zeros(&[192, 3, 16, 16])),
        ("patch_embed.proj.bias".into(), zeros(&[192])),
        ("head.weight".into(), zeros(&[2, 192])),
        ("head.bias".into(), Tensor::new(&head, &Device::Cpu).unwrap()),
        ("norm.weight".into(), zeros(&[192])),
        ("norm.bias".into(), zeros(&[192])),
    ]);
    for i in 0..12 {
        for (name, out, width) in [
            ("norm1", 192, None),
            ("attn.qkv", 576, Some(192)),
            ("attn.proj", 192, Some(192)),
            ("norm2", 192, None),
            ("mlp.fc1", 768, Some(192)),
            ("mlp.fc2", 192, Some(768)),
        ] {
            let shape: Vec<usize> = [out].into_iter().chain(width).collect();
            weights.insert(format!("blocks.{i}.{name}.weight"), zeros(&shape));
            weights.insert(format!("blocks.{i}.{name}.bias"), zeros(&[out]));
        }
    }
    let mut files = Files::new(folder);
    let file = files.path(&PICTURE_CHECK);
    candle_core::safetensors::save(&weights, &file).unwrap();
    let sum = Sha256::digest(fs::read(file).unwrap());
    let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    files.picture_check.sha256 = sum.leak();
    files
}

#[test]
fn a_refused_picture_goes_no_further() {
    let folder = tempfile::tempdir().unwrap();
    let picture = CutOut { rgba: spots() };
    let steps = Cell::new(0);
    let go_on = |progress: Progress| {
        steps.set(progress.done);
        true
    };
    let known = origin([1, 2, 3]);
    let all = |files: &Files| {
        [
            draft(files, &picture, 1, &go_on).unwrap_err(),
            finish(files, &picture, &known.draft, &go_on).unwrap_err(),
            color(files, &picture, &known, 0, &go_on).unwrap_err(),
        ]
    };
    let files = write_model(folder.path(), [1., -1.]);
    assert!(all(&files).iter().all(|error| matches!(error, Error::Refused)));
    // nothing wrong with the picture: the work goes on to the empty file of the next network
    let files = write_model(folder.path(), [-1., 1.]);
    assert!(
        all(&files).iter().all(|e| matches!(e, Error::File(name, _) if name.ends_with(IMAGE_ENCODER.name)))
    );
    // whoever changes the check gets no model, and without it there is none either
    let mut file = fs::read(files.path(&PICTURE_CHECK)).unwrap();
    *file.last_mut().unwrap() ^= 1;
    fs::write(files.path(&PICTURE_CHECK), file).unwrap();
    assert!(all(&files).iter().all(|e| e.to_string().ends_with("it is damaged or another version")));
    fs::remove_file(files.path(&PICTURE_CHECK)).unwrap();
    assert!(
        all(&files).iter().all(|e| matches!(e, Error::File(name, _) if name.ends_with(PICTURE_CHECK.name)))
    );
    assert_eq!(steps.get(), 0);
}

#[test]
fn a_missing_file_is_noticed_before_the_work_starts() {
    let steps = Cell::new(0);
    let go_on = |progress: Progress| {
        steps.set(progress.done);
        true
    };
    // the structure flow is the second file that is needed
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join(IMAGE_ENCODER.name), EMPTY).unwrap();
    let error = draft(&Files::new(folder.path()), &CutOut { rgba: spots() }, 1, &go_on).unwrap_err();
    assert!(matches!(&error, Error::File(name, _) if name.ends_with(STRUCTURE_FLOW.name)), "{error}");
    // the decoder for the colours is the last one
    let files = write_model(folder.path(), [-1., 1.]);
    fs::remove_file(files.path(&COLOR_DECODER)).unwrap();
    let error = color(&files, &CutOut { rgba: spots() }, &origin([1, 2, 3]), 0, &go_on).unwrap_err();
    assert!(matches!(&error, Error::File(name, _) if name.ends_with(COLOR_DECODER.name)), "{error}");
    assert_eq!(steps.get(), 0);
}
