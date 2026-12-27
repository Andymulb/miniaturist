use std::{fs, path::Path};

use image::{ImageFormat, ImageResult, codecs::jpeg::JpegEncoder, imageops::FilterType::Triangle};

/// Size of a picture for an agent, in bytes.
const MOST_BYTES: usize = 700_000;

/// A picture that is small enough for an agent, and its MIME type.
pub fn for_agent(file: &Path) -> ImageResult<(Vec<u8>, &'static str)> {
    let png = fs::read(file)?;
    let picture = image::load_from_memory_with_format(&png, ImageFormat::Png)?;
    if png.len() <= MOST_BYTES {
        return Ok((png, ImageFormat::Png.to_mime_type()));
    }
    let mut side = picture.width().max(picture.height());
    loop {
        let mut jpeg = Vec::new();
        picture
            .resize(side, side, Triangle)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 85))?;
        if jpeg.len() <= MOST_BYTES {
            return Ok((jpeg, ImageFormat::Jpeg.to_mime_type()));
        }
        side = side * 3 / 4;
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;

    /// Nothing is harder to pack than noise.
    #[test]
    fn even_noise_becomes_small_enough() {
        let mut state = 1_u32;
        let mut noise = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        let picture = RgbImage::from_fn(1600, 1200, |_, _| Rgb([noise(), noise(), noise()]));
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("picture.png");
        picture.save(&file).unwrap();
        let (bytes, kind) = for_agent(&file).unwrap();
        assert!(kind == "image/jpeg" && bytes.len() <= MOST_BYTES, "{kind}, {}", bytes.len());
        let seen = image::load_from_memory(&bytes).unwrap();
        let (width, height) = (seen.width() as f32, seen.height() as f32);
        assert!(width > 500.0 && (width / height - 4.0 / 3.0).abs() < 0.01, "{width} x {height}");
    }
}
