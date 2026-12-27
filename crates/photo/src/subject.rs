//! Finds the subject of a photo and cuts it out.

use std::cmp::Reverse;

use image::{GrayImage, RgbImage, imageops};

use crate::{Photo, PhotoError, Subject, apple};

/// Longest side of the picture that the automatic cut-out gets to see, in pixels. It works on 512 x 512 cells, so more
/// pixels add nothing, and from 12000 pixels on it mixes up parts of the picture (seen with macOS 27.2).
const LONGEST_SIDE: u32 = 4096;

/// From this value on, a pixel of a mask belongs to the subject.
const INSIDE: u8 = 128;

/// Margins of the closer looks, as shares of the subject's size. The 512 x 512 cells are coarse for a subject that fills
/// only a part of the photo, and any single look may lose a leg or a thin tip. The average of four closer looks, two of
/// them mirrored, has less than half the wrong pixels of the first one.
const MARGINS: [f32; 2] = [0.05, 0.1];

/// Left, top, width and height in pixels.
type Area = [u32; 4];

/// Finds the subjects of a photo, the largest first. Works on the device, nothing is sent anywhere.
pub fn find_subjects(photo: &Photo) -> Result<Vec<Subject>, PhotoError> {
    let (width, height) = photo.pixels.dimensions();
    let first = look(&photo.pixels, [0, 0, width, height], false)?;
    let subject = |number| {
        let mask = enlarge(&first, number, width, height);
        let found = bounds(&mask)?;
        let looks = MARGINS.iter().flat_map(|margin| [(margin, false), (margin, true)]);
        let closer = looks.filter_map(|(margin, mirrored)| {
            let area = widen(found, *margin, [width, height]);
            let cells = look(&photo.pixels, area, mirrored).ok()?;
            let cells = same_subject(&cells, area, &first, [width, height], number)?;
            Some((enlarge(&cells, 1, area[2], area[3]), area))
        });
        let mask = average(mask, &closer.collect::<Vec<_>>());
        bounds(&mask).map(|bounds| Subject { mask, bounds })
    };
    let subjects: Vec<_> = numbers(&first).into_iter().filter_map(subject).collect();
    if subjects.is_empty() { Err(PhotoError::NoSubject) } else { Ok(subjects) }
}

/// What the system sees in a part of the photo: 0 is background, every other number stands for a subject. In a mirror, it
/// makes other mistakes.
fn look(photo: &RgbImage, [left, top, width, height]: Area, mirrored: bool) -> Result<GrayImage, PhotoError> {
    let part = imageops::crop_imm(photo, left, top, width, height);
    let shrink = width.max(height).div_ceil(LONGEST_SIDE);
    let mut part = if shrink > 1 {
        imageops::thumbnail(&*part, (width / shrink).max(1), (height / shrink).max(1))
    } else {
        part.to_image()
    };
    if mirrored {
        imageops::flip_horizontal_in_place(&mut part);
    }
    let mut cells = apple::number_subjects(&part)?;
    if mirrored {
        imageops::flip_horizontal_in_place(&mut cells);
    }
    Ok(cells)
}

/// The numbers of the subjects, the one with the most cells first.
fn numbers(cells: &GrayImage) -> Vec<u8> {
    let mut sizes = [0; 256];
    for number in cells.iter() {
        sizes[usize::from(*number)] += 1;
    }
    let mut numbers: Vec<u8> = (1..=255).filter(|number| sizes[usize::from(*number)] > 0).collect();
    numbers.sort_by_key(|number| Reverse(sizes[usize::from(*number)]));
    numbers
}

/// Finds the subject with this number in the first look again in a closer look at `area`: 1 where it is, 0 elsewhere.
/// What the first look has given to another subject stays there.
fn same_subject(
    closer: &GrayImage,
    [left, top, width, height]: Area,
    first: &GrayImage,
    photo: [u32; 2],
    number: u8,
) -> Option<GrayImage> {
    let cell = |cell: u32, cells: u32, start: u32, length: u32, photo: u32, first: u32| {
        let pixel = f64::from(start) + (f64::from(cell) + 0.5) * f64::from(length) / f64::from(cells);
        ((pixel * f64::from(first) / f64::from(photo)) as u32).min(first - 1)
    };
    let before = GrayImage::from_fn(closer.width(), closer.height(), |x, y| {
        let x = cell(x, closer.width(), left, width, photo[0], first.width());
        let y = cell(y, closer.height(), top, height, photo[1], first.height());
        *first.get_pixel(x, y)
    });
    // More than half of a subject has to be where it was before.
    let mut balance = [0i64; 256];
    for (now, before) in closer.iter().zip(before.iter()) {
        balance[usize::from(*now)] += if *before == number { 1 } else { -1 };
    }
    let is_same = |now: u8| now > 0 && balance[usize::from(now)] > 0;
    let mut cells = closer.clone();
    for (now, before) in cells.iter_mut().zip(before.iter()) {
        *now = u8::from(is_same(*now) && (*before == number || *before == 0));
    }
    cells.iter().any(|cell| *cell > 0).then_some(cells)
}

/// Replaces a mask as large as the photo by the mean of others that show only a part of it. Nothing is in them outside
/// this part.
fn average(mut mask: GrayImage, closer: &[(GrayImage, Area)]) -> GrayImage {
    if closer.is_empty() {
        return mask;
    }
    let photo_width = mask.width() as usize;
    let mut sums = vec![0u16; mask.len()];
    for (part, [left, top, width, _]) in closer {
        for (row, values) in part.chunks_exact(*width as usize).enumerate() {
            let start = (*top as usize + row) * photo_width + *left as usize;
            sums[start..].iter_mut().zip(values).for_each(|(sum, value)| *sum += u16::from(*value));
        }
    }
    let looks = closer.len() as u16;
    mask.iter_mut().zip(sums).for_each(|(value, sum)| *value = ((sum + looks / 2) / looks) as u8);
    mask
}

/// Adds a margin around a box, given as a share of its longer side, as far as the photo reaches.
fn widen([left, top, width, height]: Area, margin: f32, photo: [u32; 2]) -> Area {
    let margin = (width.max(height) as f32 * margin).round() as u32;
    let (right, bottom) = ((left + width + margin).min(photo[0]), (top + height + margin).min(photo[1]));
    let (left, top) = (left.saturating_sub(margin).min(right), top.saturating_sub(margin).min(bottom));
    [left, top, right - left, bottom - top]
}

/// The mask of one subject, as large as the photo. The edge gets soft in the same way as in the system's own masks.
fn enlarge(cells: &GrayImage, number: u8, width: u32, height: u32) -> GrayImage {
    let soft = soften(cells, number);
    let columns: Vec<_> = blend(cells.width(), width).collect();
    let mut mask = GrayImage::new(width, height);
    for (row, (above, below, share)) in
        mask.chunks_exact_mut(width as usize).zip(blend(cells.height(), height))
    {
        let line: Vec<f32> = soft[above]
            .iter()
            .zip(&soft[below])
            .map(|(above, below)| above + (below - above) * share)
            .collect();
        if line.iter().any(|value| *value > 0.0) {
            for (pixel, &(left, right, share)) in row.iter_mut().zip(&columns) {
                *pixel = (line[left] + (line[right] - line[left]) * share).round() as u8;
            }
        }
    }
    mask
}

/// Every cell of the subject mixed with its neighbours, from 0 to 255. At the edge of the photo, the outermost cells
/// count as their own neighbours, so that a subject that goes on outside the photo stays solid up to the edge.
fn soften(cells: &GrayImage, number: u8) -> Vec<Vec<f32>> {
    const WEIGHTS: [(i64, f32); 3] = [(-1, 0.25), (0, 0.5), (1, 0.25)];
    let (width, height) = (i64::from(cells.width()), i64::from(cells.height()));
    let value = |x: i64, y: i64| {
        let cell = cells.get_pixel(x.clamp(0, width - 1) as u32, y.clamp(0, height - 1) as u32);
        if cell[0] == number { 255.0 } else { 0.0 }
    };
    let mixed = |x, y| -> f32 {
        let row = |y| -> f32 { WEIGHTS.iter().map(|(step, weight)| weight * value(x + step, y)).sum() };
        WEIGHTS.iter().map(|(step, weight)| weight * row(y + step)).sum()
    };
    (0..height).map(|y| (0..width).map(|x| mixed(x, y)).collect()).collect()
}

/// For every pixel along one side of the photo: the two cells whose centres it lies between, and the share of the
/// second one.
fn blend(cells: u32, pixels: u32) -> impl Iterator<Item = (usize, usize, f32)> {
    let last = cells - 1;
    (0..pixels).map(move |pixel| {
        let place = (pixel as f32 + 0.5) * cells as f32 / pixels as f32 - 0.5;
        let place = place.clamp(0.0, last as f32);
        (place as usize, (place as usize + 1).min(last as usize), place.fract())
    })
}

/// Box around the subject in pixels: left, top, width, height.
fn bounds(mask: &GrayImage) -> Option<Area> {
    let inside = mask.enumerate_pixels().filter(|(_, _, value)| value[0] >= INSIDE);
    let [left, top, right, bottom] =
        inside.fold([u32::MAX, u32::MAX, 0, 0], |[left, top, right, bottom], (x, y, _)| {
            [left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]
        });
    (right > 0).then(|| [left, top, right - left, bottom - top])
}

#[cfg(test)]
mod tests {
    use image::{Luma, Rgb};

    use super::*;

    /// 8 x 6 cells with subject 7 at the left edge, the larger subject 3, and a speck.
    fn cells() -> GrayImage {
        let rows = ["....33..", "77.3333.", "77.3333.", "77.3333.", "....33..", "..9....."];
        GrayImage::from_fn(8, 6, |x, y| {
            Luma([char::from(rows[y as usize].as_bytes()[x as usize]).to_digit(10).unwrap_or(0) as u8])
        })
    }

    fn photo(width: u32, height: u32) -> Photo {
        let pixels = RgbImage::from_fn(width, height, |x, y| Rgb([x as u8, y as u8, 200]));
        Photo { pixels, focal_35mm: None, mask: None }
    }

    #[test]
    fn largest_subject_comes_first() {
        assert_eq!(numbers(&cells()), [3, 7, 9]);
        let [large, small, speck] = numbers(&cells())[..]
            .try_into()
            .map(|n: [u8; 3]| n.map(|n| bounds(&enlarge(&cells(), n, 800, 600))))
            .unwrap();
        // Every cell is 100 pixels wide. The speck is too small for a subject.
        let (large, small) = (large.unwrap(), small.unwrap());
        assert!(large[0].abs_diff(300) < 30 && large[2].abs_diff(400) < 60, "{large:?}");
        assert!(small[0] == 0 && small[1].abs_diff(100) < 30 && small[3].abs_diff(300) < 60, "{small:?}");
        assert_eq!(speck, None);
    }

    #[test]
    fn a_closer_look_finds_the_same_subject_again() {
        // The left half of the photo, twice as fine. The system has numbered the subjects anew, taken both for one, and
        // found more of the left one.
        let look = |rows: [&str; 6]| {
            GrayImage::from_fn(8, 6, |x, y| {
                Luma([char::from(rows[y as usize].as_bytes()[x as usize]).to_digit(10).unwrap_or(0) as u8])
            })
        };
        let area = [0, 100, 400, 300];
        let find = |look: &GrayImage, number| {
            let found = same_subject(look, area, &cells(), [800, 600], number)?;
            Some(found.iter().map(|cell| usize::from(*cell)).sum::<usize>())
        };
        let apart = look(["11111.22", "11111.22", "11111.22", "11111.22", "11111.22", "11111.22"]);
        assert_eq!((find(&apart, 7), find(&apart, 3), find(&apart, 9)), (Some(30), Some(12), None));
        let merged = look(["11111111"; 6]);
        assert_eq!((find(&merged, 7), find(&merged, 3)), (None, None));
        let mostly_left = look(["11111.11", "11111.11", "1111....", "1111....", "1111....", "1111...."]);
        assert_eq!((find(&mostly_left, 7), find(&mostly_left, 3)), (Some(26), None));
    }

    #[test]
    fn looks_are_averaged_where_they_overlap() {
        let first = GrayImage::from_pixel(4, 3, Luma([90]));
        let closer = [
            (GrayImage::from_pixel(2, 2, Luma([255])), [1, 1, 2, 2]),
            (GrayImage::from_pixel(4, 1, Luma([10])), [0, 2, 4, 1]),
        ];
        assert_eq!(average(first.clone(), &closer).into_raw(), [0, 0, 0, 0, 0, 128, 128, 0, 5, 133, 133, 5]);
        assert_eq!(average(first.clone(), &[]), first);
    }

    #[test]
    fn masks_are_solid_inside_and_soft_at_the_edge() {
        let mask = enlarge(&cells(), 7, 800, 600);
        assert_eq!(mask.dimensions(), (800, 600));
        // Subject 7 goes on outside the photo, so it is solid up to the edge of the photo.
        assert_eq!((mask[(0, 250)], mask[(400, 250)]), (Luma([255]), Luma([0])));
        let row: Vec<_> = (0..800).map(|x| mask[(x, 250)][0]).collect();
        assert!(row.is_sorted_by(|a, b| a >= b));
        assert!(row.iter().filter(|value| (1..255).contains(*value)).count() > 50);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn says_that_it_needs_a_mac() {
        assert!(matches!(find_subjects(&photo(20, 10)), Err(PhotoError::NeedsMac)));
    }

    #[cfg(target_os = "macos")]
    mod on_a_mac {
        use std::thread;

        use super::*;

        /// Balls on a grey background, given by centre and radius.
        fn balls(width: u32, height: u32, balls: &[(f32, f32, f32)]) -> Photo {
            let pixels = RgbImage::from_fn(width, height, |x, y| {
                let ball = balls.iter().find_map(|(left, top, radius)| {
                    let (right, down) = ((x as f32 - left) / radius, (y as f32 - top) / radius);
                    let height = (1.0 - right * right - down * down).max(0.0).sqrt();
                    (height > 0.0).then(|| 0.4 + (0.5 * height - 0.3 * right - 0.3 * down).max(0.0))
                });
                ball.map_or(Rgb([180; 3]), |light| {
                    Rgb([200.0, 90.0, 40.0].map(|colour| (colour * light) as u8))
                })
            });
            Photo { pixels, focal_35mm: None, mask: None }
        }

        #[test]
        fn a_look_in_a_mirror_is_turned_back() {
            let mut photo = balls(400, 300, &[(120.0, 150.0, 80.0)]).pixels;
            let in_a_mirror = look(&photo, [0, 0, 400, 300], true).unwrap();
            assert_ne!(in_a_mirror, look(&photo, [0, 0, 400, 300], false).unwrap());
            imageops::flip_horizontal_in_place(&mut photo);
            let mirrored = look(&photo, [0, 0, 400, 300], false).unwrap();
            assert_eq!(in_a_mirror, imageops::flip_horizontal(&mirrored));
        }

        #[test]
        fn finds_a_ball() {
            // The second photo is too large for the system and gets shrunk first. In the third one, a cell of the whole
            // photo is 8 x 6 pixels large, so that a small ball needs a closer look.
            for (scale, left, top, radius) in
                [(1, 300.0, 260.0, 120.0), (10, 3000.0, 2600.0, 1200.0), (6, 1500.0, 1300.0, 90.0)]
            {
                let photo = balls(640 * scale, 480 * scale, &[(left, top, radius)]);
                let subjects = find_subjects(&photo).unwrap();
                assert_eq!(subjects.len(), 1);
                let wrong = subjects[0].mask.enumerate_pixels().filter(|(x, y, value)| {
                    (value[0] >= INSIDE) != ((*x as f32 - left).hypot(*y as f32 - top) < radius)
                });
                let share = wrong.count() as f32 / (std::f32::consts::PI * radius * radius);
                assert!(share < 0.005, "{share}");
            }
        }

        #[test]
        fn finds_nothing_in_an_empty_photo() {
            assert!(matches!(find_subjects(&balls(640, 480, &[])), Err(PhotoError::NoSubject)));
            assert!(matches!(find_subjects(&photo(0, 0)), Err(PhotoError::NoSubject)));
        }

        #[test]
        fn finds_the_same_from_every_thread() {
            let photo = balls(640, 480, &[(180.0, 260.0, 110.0), (460.0, 280.0, 80.0)]);
            let find =
                || find_subjects(&photo).unwrap().into_iter().map(|subject| subject.mask).collect::<Vec<_>>();
            let expected = find();
            assert_eq!(expected.len(), 2);
            thread::scope(|scope| {
                let threads: Vec<_> =
                    (0..4).map(|_| scope.spawn(|| (0..3).all(|_| find() == expected))).collect();
                assert!(threads.into_iter().all(|thread| thread.join().unwrap()));
            });
        }
    }
}
