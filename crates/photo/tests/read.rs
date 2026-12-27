//! Reads small made-up pictures of every kind.

use std::io::Cursor;

use image::{
    DynamicImage, GrayImage, ImageEncoder, ImageFormat, Luma, Rgb, RgbImage, Rgba, RgbaImage,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
    imageops::rotate90,
};
use miniaturist_photo::{Photo, PhotoError, read};

// Tags of TIFF files and EXIF data.
const SUBFILE_TYPE: u16 = 254;
const ORIENTATION: u16 = 274;
const EXIF: u16 = 34665;
const FOCAL_LENGTH: u16 = 37386;
const FOCAL_LENGTH_35MM: u16 = 41989;

// What the numbers of a pixel stand for in a TIFF file.
const GREY: u32 = 1;
const INKS: u32 = 5;

/// A soft gradient, which JPEG hardly changes.
fn gradient() -> RgbImage {
    RgbImage::from_fn(24, 16, |x, y| Rgb([x as u8 * 10, y as u8 * 15, 100]))
}

fn save(picture: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    picture.into().write_to(&mut file, format).unwrap();
    file.into_inner()
}

fn save_with_exif(picture: &DynamicImage, exif: &[u8], mut encoder: impl ImageEncoder) {
    encoder.set_exif_metadata(exif.to_vec()).unwrap();
    picture.write_with_encoder(encoder).unwrap();
}

fn save_jpeg(picture: RgbImage, exif: &[u8]) -> Vec<u8> {
    let mut file = Vec::new();
    save_with_exif(&picture.into(), exif, JpegEncoder::new_with_quality(&mut file, 95));
    file
}

/// A directory of a TIFF file, with a tag and one number per entry. The numbers have 16 bits where that is enough,
/// but the place of another directory always has 32.
fn directory(entries: &[(u16, u32)]) -> Vec<u8> {
    let mut bytes = (entries.len() as u16).to_le_bytes().to_vec();
    for (tag, number) in entries {
        let kind: u16 = if *number < 65536 && *tag != EXIF { 3 } else { 4 };
        bytes.extend([tag.to_le_bytes(), kind.to_le_bytes(), [1, 0], [0, 0]].concat());
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend([0; 4]); // no further directory
    bytes
}

/// A TIFF file with one directory, and what comes after it.
fn tiff(entries: &[(u16, u32)], rest: &[u8]) -> Vec<u8> {
    [b"II*\0\x08\0\0\0", directory(entries).as_slice(), rest].concat()
}

/// A TIFF file with a picture, for what the image crate doesn't write.
fn tiff_picture(width: u32, height: u32, colours: u32, extra: (u16, u32), pixels: &[u8]) -> Vec<u8> {
    let samples = if colours == GREY { 1 } else { 4 };
    let entries = |start| {
        // size, bits, not compressed, colours, start of the pixels, samples, rows, bytes
        let (size, format) = ([(256, width), (257, height)], [(258, 8), (259, 1), (262, colours)]);
        let place = [(273, start), (277, samples), (278, height), (279, pixels.len() as u32)];
        let mut entries = [size.as_slice(), &format, &place, &[extra]].concat();
        entries.sort();
        entries
    };
    let start = tiff(&entries(0), &[]).len() as u32;
    tiff(&entries(start), pixels)
}

/// EXIF data has the form of a TIFF file. What it says about the lens is in a directory of its own.
fn exif(orientation: u32, lens: (u16, u32)) -> Vec<u8> {
    let start = tiff(&[(ORIENTATION, 0), (EXIF, 0)], &[]).len() as u32;
    tiff(&[(ORIENTATION, orientation), (EXIF, start)], &directory(&[lens]))
}

fn refusal(result: Result<Photo, PhotoError>) -> String {
    match result {
        Err(PhotoError::Unreadable(reason)) => reason,
        other => panic!("not refused: {other:?}"),
    }
}

/// Largest difference of a colour value.
fn difference(a: &RgbImage, b: &RgbImage) -> u8 {
    assert_eq!(a.dimensions(), b.dimensions());
    a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

#[test]
fn reads_all_formats() {
    for (format, tolerance) in
        [(ImageFormat::Png, 0), (ImageFormat::WebP, 0), (ImageFormat::Tiff, 0), (ImageFormat::Jpeg, 12)]
    {
        let photo = read(&save(gradient(), format)).unwrap();
        assert!(difference(&photo.pixels, &gradient()) <= tolerance, "{format:?}");
        assert!(photo.mask.is_none() && photo.focal_35mm.is_none(), "{format:?}");
    }
}

#[test]
fn reads_grey_and_16_bit() {
    let grey = GrayImage::from_fn(24, 16, |x, y| Luma([(x * 5 + y * 8) as u8]));
    let expected = DynamicImage::from(grey.clone()).into_rgb8();
    let deep = DynamicImage::from(grey.clone()).into_luma16();
    assert_eq!(read(&save(grey, ImageFormat::Png)).unwrap().pixels, expected);
    assert_eq!(read(&save(deep, ImageFormat::Png)).unwrap().pixels, expected);
    let deep = DynamicImage::from(gradient()).into_rgb16();
    assert_eq!(read(&save(deep, ImageFormat::Tiff)).unwrap().pixels, gradient());
}

#[test]
fn reads_print_colours() {
    let white_black_cyan = [[0, 0, 0, 0], [0, 0, 0, 255], [255, 0, 0, 0]].concat();
    let pixels = read(&tiff_picture(3, 1, INKS, (ORIENTATION, 1), &white_black_cyan)).unwrap().pixels;
    assert_eq!((pixels[(0, 0)], pixels[(1, 0)]), (Rgb([255; 3]), Rgb([0; 3])));
    let Rgb([red, _, blue]) = pixels[(2, 0)];
    assert!(red < 50 && blue > 200);
}

#[test]
fn turns_photos_upright() {
    // The rows "abc" and "def", of which only the second is visible, and what they turn into for every orientation.
    let stored =
        RgbaImage::from_fn(3, 2, |x, y| Rgba([b"abcdef"[(y * 3 + x) as usize], 0, 0, y as u8 * 255]));
    let upright =
        ["abc/def", "cba/fed", "fed/cba", "def/abc", "ad/be/cf", "da/eb/fc", "fc/eb/da", "cf/be/ad"];
    for (orientation, expected) in (1..).zip(upright) {
        let exif = exif(orientation, (FOCAL_LENGTH_35MM, 26));
        let (mut png, mut webp) = (Vec::new(), Vec::new());
        save_with_exif(&stored.clone().into(), &exif, PngEncoder::new(&mut png));
        save_with_exif(&stored.clone().into(), &exif, WebPEncoder::new_lossless(&mut webp));
        for file in [png, webp] {
            let Photo { pixels, mask, .. } = read(&file).unwrap();
            let rows = pixels.rows().map(|row| row.map(|pixel| char::from(pixel[0])).collect::<String>());
            assert_eq!(rows.collect::<Vec<_>>().join("/"), expected);
            let visible = pixels.pixels().map(|pixel| if pixel[0] >= b'd' { 255 } else { 0 });
            assert!(mask.unwrap().iter().copied().eq(visible));
        }
    }

    let photo = read(&save_jpeg(gradient(), &exif(6, (FOCAL_LENGTH_35MM, 26)))).unwrap();
    assert!(difference(&photo.pixels, &rotate90(&gradient())) <= 12);
    let photo = read(&tiff_picture(2, 1, GREY, (ORIENTATION, 6), &[10, 20])).unwrap();
    assert_eq!((photo.pixels.dimensions(), photo.pixels[(0, 1)]), ((1, 2), Rgb([20; 3])));
}

#[test]
fn takes_the_focal_length_for_35_mm_only() {
    let focal = |lens| read(&save_jpeg(gradient(), &exif(1, lens))).unwrap().focal_35mm;
    assert_eq!(focal((FOCAL_LENGTH_35MM, 26)), Some(26.0));
    assert_eq!(focal((FOCAL_LENGTH_35MM, 0)), None, "0 means unknown");
    assert_eq!(focal((FOCAL_LENGTH, 5)), None);
}

#[test]
fn takes_transparency_as_the_mask() {
    let see_through = |alpha: fn(u32) -> u8| RgbaImage::from_fn(8, 4, |x, _| Rgba([200, 100, 50, alpha(x)]));
    let cut_out = see_through(|x| [0, 0, 60, 200, 255, 255, 255, 255][x as usize]);
    for format in [ImageFormat::Png, ImageFormat::WebP] {
        let photo = read(&save(cut_out.clone(), format)).unwrap();
        let mask = photo.mask.unwrap();
        assert_eq!(
            mask.rows().next().unwrap().map(|value| value[0]).collect::<Vec<_>>(),
            [0, 0, 60, 200, 255, 255, 255, 255]
        );
        assert_eq!(photo.pixels[(4, 0)], Rgb([200, 100, 50]));
    }
    let solid = read(&save(see_through(|_| 255), ImageFormat::Png)).unwrap();
    assert!(solid.mask.is_none());
    refusal(read(&save(see_through(|_| 0), ImageFormat::Png)));
}

#[test]
fn refuses_too_many_pixels_before_decoding() {
    let claim = |side| tiff_picture(side, side, GREY, (ORIENTATION, 1), &[]); // about 130 bytes
    let Err(PhotoError::TooLarge { found, limit }) = read(&claim(20_000)) else { panic!("not refused") };
    assert_eq!((found, limit), (400, 200));
    assert!(matches!(read(&claim(u32::MAX)), Err(PhotoError::TooLarge { .. })));
    refusal(read(&claim(14_142)));
    refusal(read(&claim(0)));
}

#[test]
fn refuses_what_is_not_a_photo() {
    refusal(read(b""));
    refusal(read(b"Dear Sir or Madam"));
    let png = save(gradient(), ImageFormat::Png);
    refusal(read(&png[..png.len() / 2]));
    // What stands in front of the pixels can hold a small picture with an end of its own.
    let front = [exif(1, (FOCAL_LENGTH_35MM, 26)), vec![0xff, 0xd8, 0xff, 0xd9]].concat();
    let mut jpeg = save_jpeg(gradient(), &front);
    jpeg.extend(b"More, such as a short film");
    read(&jpeg).unwrap();
    refusal(read(&jpeg[..jpeg.len() - 30]));

    let thumbnail = tiff_picture(1, 1, GREY, (SUBFILE_TYPE, 1), &[0]);
    assert_eq!(refusal(read(&thumbnail)), "it is a raw file of a camera, export it as JPEG");
}

#[cfg(target_os = "macos")]
mod on_a_mac {
    use std::{fs, process::Command};

    use image::imageops::{FilterType, resize};

    use super::*;

    const EXTRA_SAMPLES: u16 = 338;
    /// Red, green, blue and alpha.
    const LIGHTS: u32 = 2;

    fn save_png(picture: &RgbImage, profile: Vec<u8>) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = PngEncoder::new(&mut file);
        encoder.set_icc_profile(profile).unwrap();
        picture.write_with_encoder(encoder).unwrap();
        file
    }

    #[test]
    fn converts_colours_to_srgb() {
        let mut display_p3 = fs::read("/System/Library/ColorSync/Profiles/Display P3.icc").unwrap();
        let red = RgbImage::from_pixel(300, 600, Rgb([234, 51, 35])); // the red of sRGB, as Display P3
        let photo = read(&save_png(&red, display_p3.clone())).unwrap();
        assert!(difference(&photo.pixels, &RgbImage::from_pixel(300, 600, Rgb([255, 0, 0]))) <= 3);

        // The system can't use this curve. It complains on the console and draws nothing, but the photo has to stay.
        let curve = display_p3.windows(4).position(|bytes| bytes == b"para").unwrap();
        display_p3[curve + 27..curve + 29].fill(0xff);
        let photo = read(&save_png(&red, display_p3)).unwrap();
        assert_eq!(difference(&photo.pixels, &red), 0);
    }

    #[test]
    fn divides_colours_by_alpha() {
        // Programs for the Mac save a cut-out like this. The colour is the same everywhere.
        let multiplied = [[200, 100, 50, 255], [100, 50, 25, 128], [50, 25, 13, 64]].concat();
        let photo = read(&tiff_picture(3, 1, LIGHTS, (EXTRA_SAMPLES, 1), &multiplied)).unwrap();
        assert!(difference(&photo.pixels, &RgbImage::from_pixel(3, 1, Rgb([200, 100, 50]))) <= 2);
        assert_eq!(photo.mask.unwrap().into_raw(), [255, 128, 64]);
    }

    #[test]
    fn reads_heic() {
        let folder = tempfile::tempdir().unwrap();
        let (jpeg, heic) = (folder.path().join("photo.jpg"), folder.path().join("photo.heic"));
        let picture = resize(&gradient(), 240, 160, FilterType::Triangle);
        fs::write(&jpeg, save_jpeg(picture.clone(), &exif(6, (FOCAL_LENGTH_35MM, 26)))).unwrap();
        let sips = Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"])
            .arg(&jpeg)
            .arg("--out")
            .arg(&heic)
            .output();
        assert!(sips.unwrap().status.success());

        let file = fs::read(&heic).unwrap();
        let photo = read(&file).unwrap();
        assert!(difference(&photo.pixels, &rotate90(&picture)) <= 12);
        assert_eq!(photo.focal_35mm, Some(26.0));
        assert!(photo.mask.is_none());
        refusal(read(&file[..file.len() / 2]));
    }
}
