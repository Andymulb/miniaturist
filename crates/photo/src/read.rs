//! Turns the bytes of a picture file into a [`Photo`].

use std::io::Cursor;

use exif::{Context, Exif, In, Tag};
use image::{
    DynamicImage, GenericImageView, GrayImage, ImageDecoder, ImageError, ImageFormat, ImageReader,
    ImageResult, Limits, Luma, metadata::Orientation,
};

use crate::{Photo, PhotoError, apple};

/// Most megapixels the app accepts.
const LIMIT: u32 = 200;

/// A picture as it lies in the file.
pub struct Decoded {
    pub picture: DynamicImage,
    pub orientation: Orientation,
    /// Colour profile, if the colours still have to be converted to sRGB.
    pub profile: Option<Vec<u8>>,
}

/// Reads JPEG, PNG, WebP and TIFF, and on a Mac HEIC too. On a Mac, the colours come out as sRGB. Other systems leave
/// them as they are in the file.
pub fn read(bytes: &[u8]) -> Result<Photo, PhotoError> {
    let exif = read_exif(bytes);
    let number = |tag| exif.as_ref()?.get_field(tag, In::PRIMARY)?.value.get_uint(0);

    let is_tiff = image::guess_format(bytes).is_ok_and(|format| format == ImageFormat::Tiff);
    let is_raw = is_tiff && number(Tag(Context::Tiff, 254)) == Some(1);
    // Many programs multiply the colours in a TIFF file with alpha. The image crate doesn't tell.
    let is_multiplied = is_tiff && number(Tag(Context::Tiff, 338)) == Some(1);
    let Decoded { mut picture, orientation, profile } = if is_raw {
        decode_raw(bytes)
    } else if is_multiplied {
        apple::decode(bytes).or_else(|_| decode(bytes))
    } else {
        decode(bytes)
    }?;
    picture.apply_orientation(orientation);
    let mask = transparency(&picture)?;
    let mut pixels = picture.into_rgb8();
    if let Some(profile) = profile {
        apple::convert_to_srgb(&mut pixels, &profile);
    }
    // Cameras write 0 if they don't know the lens.
    let focal_35mm = number(Tag::FocalLengthIn35mmFilm).filter(|mm| *mm > 0).map(|mm| mm as f32);
    Ok(Photo { pixels, focal_35mm, mask })
}

/// Tells from the first bytes whether a file is a picture. That doesn't mean that it can be read.
pub fn is_picture(bytes: &[u8]) -> bool {
    // HEIC begins like a video, with another name behind that.
    const HEIC: [&[u8]; 6] = [b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1"];
    let is_heic =
        bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|kind| HEIC.contains(&kind));
    is_heic || image::guess_format(bytes).is_ok()
}

fn read_exif(bytes: &[u8]) -> Option<Exif> {
    exif::Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut Cursor::new(bytes))
        .or_else(|error| error.distill_partial_result(|_| ()))
        .ok()
}

/// Decodes with the image crate, and with the system what that doesn't know.
fn decode(bytes: &[u8]) -> Result<Decoded, PhotoError> {
    let Some(decoded) = decode_with_image_crate(bytes)? else { return apple::decode(bytes) };
    // The image crate has turned grey and print colours into RGB, so their profile no longer fits. The system knows
    // how to use it.
    if decoded.profile.as_ref().is_some_and(|profile| profile.get(16..20) != Some(b"RGB ")) {
        return apple::decode(bytes).or(Ok(Decoded { profile: None, ..decoded }));
    }
    Ok(decoded)
}

/// Camera raw files are TIFF files that start with a thumbnail. Whoever doesn't know the camera takes that for the
/// photo, and this can happen to the system too.
fn decode_raw(bytes: &[u8]) -> Result<Decoded, PhotoError> {
    let photo = apple::decode(bytes).ok().filter(|decoded| decoded.picture.width() > 1000);
    photo.ok_or_else(|| unreadable("it is a raw file of a camera, export it as JPEG"))
}

/// `None` if the image crate doesn't know the format.
fn decode_with_image_crate(bytes: &[u8]) -> Result<Option<Decoded>, PhotoError> {
    let Ok(format) = image::guess_format(bytes) else { return Ok(None) };
    if format == ImageFormat::Jpeg && is_cut_off(bytes) {
        return Err(unreadable("it ends early, maybe it wasn't copied completely"));
    }
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let Some(mut decoder) = supported(reader.into_decoder())? else { return Ok(None) };

    let (width, height) = decoder.dimensions();
    check_size(u64::from(width) * u64::from(height))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().unwrap_or(None);

    let mut limits = Limits::default();
    limits.max_alloc = Some(u64::from(LIMIT) * 1_000_000 * 8); // four channels of 16 bits
    decoder.set_limits(limits).map_err(unreadable)?;
    let picture = supported(DynamicImage::from_decoder(decoder))?;
    Ok(picture.map(|picture| Decoded { picture, orientation, profile }))
}

/// True if a JPEG file lacks its end. The image crate just paints the missing part of the picture grey.
fn is_cut_off(jpeg: &[u8]) -> bool {
    let mut rest = &jpeg[2..];
    // Everything in front of the pixels says how long it is.
    while let [0xff, kind, high, low, ..] = *rest {
        rest = match kind {
            0xda => return !rest.windows(2).rev().any(|mark| mark == [0xff, 0xd9]),
            0xff => &rest[1..],
            _ => rest.get(2 + usize::from(u16::from_be_bytes([high, low]))..).unwrap_or_default(),
        };
    }
    false
}

/// `None` if the image crate doesn't know the format.
fn supported<T>(result: ImageResult<T>) -> Result<Option<T>, PhotoError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(ImageError::Unsupported(_)) => Ok(None),
        Err(error) => Err(unreadable(error)),
    }
}

/// Has to be called before anything is decoded, because a small file can claim to be a huge picture.
pub fn check_size(pixels: u64) -> Result<(), PhotoError> {
    let found = u32::try_from(pixels.div_ceil(1_000_000)).unwrap_or(u32::MAX);
    if found > LIMIT { Err(PhotoError::TooLarge { found, limit: LIMIT }) } else { Ok(()) }
}

/// The transparency of a cut-out. Photos with an alpha channel that hides nothing are none.
fn transparency(picture: &DynamicImage) -> Result<Option<GrayImage>, PhotoError> {
    if !picture.color().has_alpha() {
        return Ok(None);
    }
    let (width, height) = picture.dimensions();
    let alpha = GrayImage::from_fn(width, height, |x, y| Luma([picture.get_pixel(x, y)[3]]));
    if alpha.iter().all(|alpha| *alpha == 0) {
        return Err(unreadable("nothing in it is visible, maybe the file is damaged"));
    }
    Ok(alpha.iter().any(|alpha| *alpha < 128).then_some(alpha))
}

pub fn unreadable(reason: impl ToString) -> PhotoError {
    PhotoError::Unreadable(reason.to_string().trim().to_owned())
}
