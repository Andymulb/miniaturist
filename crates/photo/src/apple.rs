//! What only a Mac has: its picture decoder, its colour profiles and its automatic cut-out.
//!
//! All unsafe code of the app is in this file.
#![allow(unsafe_code)]

use std::{ptr, slice};

use image::{DynamicImage, GrayImage, RgbImage, RgbaImage, metadata::Orientation};
use objc2::{
    AnyThread,
    rc::{Retained, autoreleasepool},
};
use objc2_core_foundation::{
    CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGContext, CGDataProvider,
    CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_OneComponent8,
    kCVReturnSuccess,
};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_image_io::{CGImageSource, kCGImagePropertyOrientation};
use objc2_vision::{VNGenerateForegroundInstanceMaskRequest, VNImageRequestHandler};

use crate::{
    PhotoError,
    read::{Decoded, check_size, unreadable},
};

/// Decodes whatever the system knows, HEIC above all. The colours come out as sRGB.
pub fn decode(bytes: &[u8]) -> Result<Decoded, PhotoError> {
    autoreleasepool(|_| {
        let unknown = || unreadable("it is damaged, or not a JPEG, PNG, WebP, TIFF or HEIC file");
        let (image, orientation) = open(bytes).ok_or_else(unknown)?;
        // Nothing is decoded before the picture is drawn.
        check_size(CGImage::width(Some(&image)) as u64 * CGImage::height(Some(&image)) as u64)?;
        let picture = DynamicImage::ImageRgba8(draw(&image).ok_or_else(unknown)?);
        Ok(Decoded { picture, orientation, profile: None })
    })
}

/// The picture in a file, and how it has to be turned.
fn open(bytes: &[u8]) -> Option<(CFRetained<CGImage>, Orientation)> {
    // SAFETY: there are no options whose type could be wrong. The properties are documented to have text as keys, and
    // the type of the one that is used gets checked.
    unsafe {
        let source = CGImageSource::with_data(&CFData::from_bytes(bytes), None)?;
        let index = source.primary_image_index();
        let image = source.image_at_index(index, None)?;
        let properties = source.properties_at_index(index, None)?;
        let properties = CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(properties);
        let orientation = properties
            .get(kCGImagePropertyOrientation)
            .and_then(|value| value.downcast::<CFNumber>().ok()?.as_i32()?.try_into().ok())
            .and_then(Orientation::from_exif);
        Some((image, orientation.unwrap_or(Orientation::NoTransforms)))
    }
}

fn srgb() -> Option<CFRetained<CGColorSpace>> {
    // SAFETY: a constant of the system.
    CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
}

/// The pixels of a picture as sRGB, unless the system can't decode it or can't use its colour profile.
fn draw(image: &CGImage) -> Option<RgbaImage> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let mut pixels = vec![0; width * height * 4];
    let layout = CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: `pixels` has `height` rows of `width * 4` bytes. The canvas is gone before they are used again.
    let canvas = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            srgb().as_deref(),
            layout,
        )
    }?;
    let area = CGRect::new(CGPoint::ZERO, CGSize::new(width as f64, height as f64));
    CGContext::draw_image(Some(&canvas), area, Some(image));
    drop(canvas);
    // The system doesn't tell when something is wrong, it just draws nothing.
    if pixels.iter().skip(3).step_by(4).all(|alpha| *alpha == 0) {
        return None;
    }

    // The system has multiplied the colours with alpha.
    for [red, green, blue, alpha] in pixels.as_chunks_mut::<4>().0 {
        if (1..255).contains(alpha) {
            let alpha = u32::from(*alpha);
            for colour in [red, green, blue] {
                *colour = ((u32::from(*colour) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(width as u32, height as u32, pixels)
}

/// Rows of red, green and blue pixels as a picture of the system.
fn wrap(pixels: &[u8], width: u32, colours: &CGColorSpace) -> Option<CFRetained<CGImage>> {
    let width = width as usize;
    let height = pixels.len().checked_div(width * 3)?;
    let pixels = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(pixels)))?;
    let layout = CGBitmapInfo(CGImageAlphaInfo::None.0);
    let intent = CGColorRenderingIntent::RenderingIntentDefault;
    // SAFETY: the null pointer means that the values are to be used as they are.
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            24,
            width * 3,
            Some(colours),
            layout,
            Some(&pixels),
            ptr::null(),
            false,
            intent,
        )
    }
}

/// Converts colours to sRGB. A broken profile changes nothing.
pub fn convert_to_srgb(photo: &mut RgbImage, profile: &[u8]) {
    autoreleasepool(|_| {
        let profile = CFData::from_bytes(profile);
        // SAFETY: the function takes a profile as data.
        let Some(colours) = (unsafe { CGColorSpace::with_icc_data(Some(&profile)) }) else { return };
        // Some rows at a time, because the system needs two copies of the pixels.
        let width = photo.width();
        for rows in photo.chunks_mut(width as usize * 3 * 256) {
            let Some(converted) = wrap(rows, width, &colours).and_then(|rows| draw(&rows)) else { return };
            for (old, new) in rows.as_chunks_mut::<3>().0.iter_mut().zip(converted.pixels()) {
                old.copy_from_slice(&new.0[..3]);
            }
        }
    })
}

/// Finds the subjects with Apple Vision. Returns a coarse picture that covers the whole photo: 0 is background, every
/// other number stands for a subject.
pub fn number_subjects(photo: &RgbImage) -> Result<GrayImage, PhotoError> {
    autoreleasepool(|_| {
        let photo = srgb().and_then(|srgb| wrap(photo, photo.width(), &srgb)).ok_or(PhotoError::NoSubject)?;
        // SAFETY: there are no options whose type could be wrong, and the request is done when its results are read.
        let cells = unsafe {
            let handler = VNImageRequestHandler::alloc();
            let handler =
                VNImageRequestHandler::initWithCGImage_options(handler, &photo, &NSDictionary::new());
            let request = VNGenerateForegroundInstanceMaskRequest::new();
            let requests = [Retained::into_super(Retained::into_super(request.clone()))];
            handler
                .performRequests_error(&NSArray::from_retained_slice(&requests))
                .map_err(|error| PhotoError::CutOutFailed(error.localizedDescription().to_string()))?;
            request
                .results()
                .and_then(|results| results.firstObject())
                .ok_or(PhotoError::NoSubject)?
                .instanceMask()
        };
        copy(&cells).ok_or_else(|| {
            PhotoError::CutOutFailed("the answer of the system is in an unknown form".to_owned())
        })
    })
}

/// Copies a picture that has one byte per pixel.
fn copy(buffer: &CVPixelBuffer) -> Option<GrayImage> {
    let read_only = CVPixelBufferLockFlags::ReadOnly;
    let is_bytes = CVPixelBufferGetPixelFormatType(buffer) == kCVPixelFormatType_OneComponent8;
    // SAFETY: the buffer is unlocked again below.
    if !is_bytes || unsafe { CVPixelBufferLockBaseAddress(buffer, read_only) } != kCVReturnSuccess {
        return None;
    }
    let (width, height) = (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer));
    let (start, row) =
        (CVPixelBufferGetBaseAddress(buffer).cast::<u8>(), CVPixelBufferGetBytesPerRow(buffer));
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        // SAFETY: a locked buffer has `height` rows. Each is `row` bytes long, of which `width` are pixels.
        pixels.extend_from_slice(unsafe { slice::from_raw_parts(start.add(y * row), width) });
    }
    // SAFETY: the buffer is locked with the same flags.
    unsafe { CVPixelBufferUnlockBaseAddress(buffer, read_only) };
    GrayImage::from_raw(width as u32, height as u32, pixels)
}
