//! Small made-up figures, photographed from known places.

mod shapes;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use glam::{Affine3A, Vec3, vec3};
use image::{GrayImage, Luma, imageops};
use miniaturist_geometry::{
    Mesh,
    picture::{Camera, outline},
};
use shapes::{EAR, FOCAL, SIZE, animal, block, can, chair, egg, shoot, without_tail};

use super::*;
use crate::{fit::Fit, pose::Pose};

fn compared(figure: &Mesh, mask: &GrayImage, focal_35mm: Option<f32>) -> PhotoResult {
    compare(figure, &[PhotoOutline { mask, focal_35mm }], &|| false).unwrap().photos.remove(0)
}

/// Angle between the lines of sight of two cameras in degrees.
fn apart(a: &Camera, b: &Camera) -> f32 {
    let line = |camera: &Camera| Vec3::from(camera.from_world.matrix3.transpose().z_axis);
    line(a).angle_between(line(b)).to_degrees()
}

#[test]
fn the_same_figure_matches_from_any_side() {
    let figure = animal(0.0);
    let shots = [(15.0, 5.0), (80.0, 20.0), (140.0, 35.0), (-70.0, 10.0), (-150.0, 60.0)]
        .map(|(side, above)| shoot(&figure, side, above));
    let photos: Vec<_> = (shots.iter().enumerate())
        .map(|(i, (mask, _))| PhotoOutline { mask, focal_35mm: FOCAL.filter(|_| i % 2 == 0) })
        .collect();
    let result = compare(&figure, &photos, &|| false).unwrap();
    for (photo, (_, camera)) in result.photos.iter().zip(&shots) {
        assert_eq!((photo.verdict, photo.differences.len()), (Verdict::Matches, 0));
        assert!(apart(&photo.camera, camera) < 1.0 && photo.error < 2.1, "{photo:?}");
    }
    assert!(result.depth_checked);
}

#[test]
fn only_photos_from_clearly_different_sides_show_the_depth() {
    let depth_checked = |short: f32, sides: [f32; 2]| {
        let masks = sides.map(|side| shoot(&animal(0.0), side, 10.0).0);
        let photos = masks.each_ref().map(|mask| PhotoOutline { mask, focal_35mm: FOCAL });
        compare(&animal(short), &photos, &|| false).unwrap().depth_checked
    };
    assert!(depth_checked(0.0, [0.0, 80.0]));
    // Nearly from the same side, and from two opposite sides.
    assert!(!depth_checked(0.0, [0.0, 30.0]) && !depth_checked(0.0, [20.0, 200.0]));
    // A figure that differs isn't confirmed by anything.
    assert!(!depth_checked(4.0, [-20.0, 60.0]));
}

#[test]
fn a_photo_from_nearby_fits_too() {
    // The wide lens of a telephone, 6 cm away from the middle of an animal that is 9 cm long.
    let figure = animal(0.0);
    let middle = figure.bounds().unwrap().center();
    let mut camera = shoot(&figure, 110.0, 25.0).1;
    camera.from_world.translation.z -= camera.from_world.transform_point3(middle).z + 60.0;
    camera.focal = 13.0 / 43.27 * (SIZE.width as f32).hypot(SIZE.height as f32);
    let result = compared(&figure, &outline(&figure, &camera, SIZE), Some(13.0));
    assert!(result.verdict == Verdict::Matches && apart(&result.camera, &camera) < 1.0, "{result:?}");
}

#[test]
fn a_can_from_the_front_fits_from_several_places() {
    // Its handle is hidden behind it, so nobody knows which way it is turned.
    let (mask, _) = shoot(&can(3.0), 90.0, 5.0);
    let result = compared(&can(0.0), &mask, None);
    assert!(result.verdict == Verdict::SeveralPlaces && result.differences.is_empty(), "{result:?}");
}

#[test]
fn finds_a_short_ear_on_figures_of_any_size() {
    for height in [20.0, 300.0] {
        // Millimetres on this figure per millimetre on a figure 72 mm high.
        let mm = height / 72.0;
        let scaled = |mut figure: Mesh| {
            figure.transform(Affine3A::from_scale(Vec3::splat(mm)));
            figure
        };
        let (mask, camera) = shoot(&scaled(animal(0.0)), -20.0, 15.0);
        let result = compared(&scaled(animal(3.0)), &mask, None);
        let [ear] = result.differences[..] else { panic!("{result:?}") };
        let (tip, _) = camera.project(EAR * mm).unwrap();
        assert_eq!((result.verdict, ear.kind), (Verdict::Differs, Kind::Missing));
        assert!((ear.size / mm - 3.0).abs() < 0.4 && result.error < 1.6 * mm, "{result:?}");
        assert!(ear.on_figure.distance(EAR * mm) < 4.0 * mm && ear.in_photo.distance(tip) < 15.0, "{ear:?}");
    }
}

#[test]
fn finds_an_ear_that_is_too_long() {
    let (mask, _) = shoot(&animal(3.0), 200.0, 25.0);
    let result = compared(&animal(0.0), &mask, FOCAL);
    let [ear] = result.differences[..] else { panic!("{result:?}") };
    assert_eq!((result.verdict, ear.kind), (Verdict::Differs, Kind::Extra));
    assert!((ear.size - 3.0).abs() < 0.4 && ear.on_figure.distance(EAR) < 4.0, "{ear:?}");
}

#[test]
fn finds_a_short_leg_of_a_chair() {
    let (mask, _) = shoot(&chair(0.0), 60.0, 25.0);
    let result = compared(&chair(3.0), &mask, None);
    let [leg] = result.differences[..] else { panic!("{result:?}") };
    assert_eq!((result.verdict, leg.kind), (Verdict::Differs, Kind::Missing));
    // From 25 degrees above, it looks 2.7 mm too short.
    assert!((leg.size - 2.7).abs() < 0.5 && leg.on_figure.distance(vec3(18.0, -18.0, 3.0)) < 4.0, "{leg:?}");
}

#[test]
fn a_wrong_handle_does_not_turn_the_camera() {
    for (side, above) in [(-35.0, 10.0), (25.0, 30.0), (40.0, 20.0)] {
        let (mask, camera) = shoot(&can(0.0), side, above);
        let result = compared(&can(3.0), &mask, None);
        assert!(apart(&result.camera, &camera) < 1.5, "{result:?}");
        // Its outer edge is too far in, and so is its inner edge.
        let seen = 3.0 * f32::cos(f32::to_radians(side));
        for (kind, x) in [(Kind::Missing, -35.0), (Kind::Extra, -31.0)] {
            let edge = result.differences.iter().find(|d| d.kind == kind).unwrap();
            assert!((edge.size - seen).abs() < 0.6 && (edge.on_figure.x - x).abs() < 1.0, "{result:?}");
        }
    }
}

#[test]
fn a_mirrored_figure_does_not_match() {
    let (mask, _) = shoot(&animal(0.0), 40.0, 20.0);
    let mut mirrored = animal(0.0);
    mirrored.transform(Affine3A::from_scale(vec3(1.0, -1.0, 1.0)));
    assert_ne!(compared(&mirrored, &mask, FOCAL).verdict, Verdict::Matches);
}

#[test]
fn says_nothing_about_what_the_photo_does_not_show() {
    // The border of the photo cuts off the tail, which this figure doesn't have. The photo was cropped, so what its
    // file says about the lens is wrong.
    let (mask, camera) = shoot(&animal(0.0), 0.0, 15.0);
    let border = camera.project(vec3(-19.0, 0.0, 44.0)).unwrap().0.x as u32;
    let mask = imageops::crop_imm(&mask, border, 0, SIZE.width - border, SIZE.height).to_image();
    let result = compared(&without_tail(0.0), &mask, FOCAL);
    assert_eq!((result.verdict, result.differences.len()), (Verdict::Matches, 0), "{result:?}");
    assert!(apart(&result.camera, &camera) < 2.0);
}

#[test]
fn what_is_extra_ends_at_the_border_of_the_photo() {
    // The subject's tail stands up just beyond the border, and that of the figure 3 mm nearer to the body.
    let with_tail = |x: f32| {
        let mut figure = without_tail(0.0);
        figure.append(&egg(vec3(x, 0.0, 58.0), vec3(3.0, 3.0, 22.0)));
        figure.append(&egg(vec3((x - 25.0) / 2.0, 0.0, 40.0), vec3((-25.0 - x) / 2.0 + 3.0, 3.0, 3.0)));
        figure
    };
    let (mask, camera) = shoot(&with_tail(-44.0), 0.0, 10.0);
    let border = camera.project(vec3(-40.0, 0.0, 58.0)).unwrap().0.x as u32;
    let mask = imageops::crop_imm(&mask, border, 0, SIZE.width - border, SIZE.height).to_image();
    let result = compared(&with_tail(-41.0), &mask, None);
    assert!(result.differences.iter().all(|place| place.size < 3.0), "{result:?}");
}

#[test]
fn a_wrong_focal_length_in_the_file_does_no_harm() {
    // As if the photo had been cropped to a half or a quarter, which leaves the file's value as it was.
    let (mask, camera) = shoot(&animal(0.0), -30.0, 15.0);
    for part in [0.5, 0.25] {
        let result = compared(&animal(3.0), &mask, FOCAL.map(|mm| mm * part));
        let [ear] = result.differences[..] else { panic!("{result:?}") };
        assert!(ear.kind == Kind::Missing && ear.on_figure.distance(EAR) < 4.0, "{result:?}");
        assert!(apart(&result.camera, &camera) < 2.0, "{result:?}");
    }
}

#[test]
fn a_cropped_photo_with_an_old_focal_length_shows_the_camera() {
    // The subject stands at the left border, but the file still tells the lens of the whole photo.
    for (side, above) in [(40.0, 15.0), (75.0, 5.0), (75.0, 30.0)] {
        let (mask, camera) = shoot(&animal(0.0), side, above);
        let left = mask.enumerate_pixels().filter(|(.., v)| v.0[0] > 0).map(|(x, ..)| x).min().unwrap() - 15;
        let part = imageops::crop_imm(&mask, left, 0, SIZE.width - left, SIZE.height).to_image();
        let result = compared(&animal(0.0), &part, FOCAL);
        assert!(result.verdict == Verdict::Matches && apart(&result.camera, &camera) < 2.0, "{result:?}");
    }
}

#[test]
fn the_focal_length_in_the_file_compares_diagonals() {
    // An upright photo of a telephone: three units wide and four high. Its lens is as long as the film's diagonal.
    let (mask, _) = shoot(&animal(0.0), 20.0, 10.0);
    let mask = imageops::crop_imm(&mask, 225, 0, 450, 600).to_image();
    let look = Look::new(&mask).unwrap();
    let hints = Hints::new(&PhotoOutline { mask: &mask, focal_35mm: Some(43.27) }, &look);
    assert!((hints.focal.unwrap() / f64::from(750.0 * look.scale) - 1.0).abs() < 1e-3);
}

#[test]
fn stray_pieces_of_a_cut_out_change_nothing() {
    let (clean, camera) = shoot(&animal(0.0), -20.0, 15.0);
    let muzzle = camera.project(vec3(47.0, 7.0, 53.0)).unwrap().0.as_i64vec2();
    let mut dirty = clean.clone();
    // Two are about half a millimetre wide, one is a whisker right beside the muzzle, and one is 5 mm wide.
    for (x, y, wide, high) in
        [(3, 3, 4, 4), (890, 590, 4, 4), (muzzle.x + 8, muzzle.y, 14, 1), (20, 500, 40, 40)]
    {
        imageops::replace(&mut dirty, &GrayImage::from_pixel(wide, high, Luma([255])), x, y);
    }
    let [scale, same] = [&clean, &dirty].map(|mask| Look::new(mask).unwrap().scale);
    assert!((scale / same - 1.0).abs() < 0.01, "{scale} {same}");
    let [clean, dirty] = [clean, dirty].map(|mask| compared(&animal(3.0), &mask, FOCAL));
    assert!(clean.differences.len() == 1 && dirty.differences.len() == 1, "{clean:?} {dirty:?}");
    assert!((clean.differences[0].size - dirty.differences[0].size).abs() < 0.1, "{clean:?} {dirty:?}");
    assert!(apart(&clean.camera, &dirty.camera) < 0.2);
}

#[test]
fn what_a_pole_hides_parts_no_subject() {
    let (mut mask, camera) = shoot(&animal(0.0), 0.0, 15.0);
    // Only the head is on its right.
    let pole = camera.project(vec3(14.0, 0.0, 50.0)).unwrap().0.x as i64;
    imageops::replace(&mut mask, &GrayImage::new(12, SIZE.height), pole, 0);
    let result = compared(&animal(0.0), &mask, FOCAL);
    assert!(result.verdict == Verdict::Matches && apart(&result.camera, &camera) < 1.0, "{result:?}");
}

#[test]
fn measures_what_reaches_far_beyond_the_subject() {
    let tail = |length: f32| {
        let mut figure = without_tail(0.0);
        let half = length / 2.0;
        figure.append(&egg(vec3(-25.0 - half, 0.0, 40.0), vec3(half, 3.0, 3.0)));
        figure
    };
    let (mask, _) = shoot(&tail(10.0), 0.0, 10.0);
    let result = compared(&tail(28.0), &mask, FOCAL);
    let [end] = result.differences[..] else { panic!("{result:?}") };
    assert!(end.kind == Kind::Extra && (end.size - 18.0).abs() < 0.5, "{end:?}");
    assert!(end.on_figure.distance(vec3(-53.0, 0.0, 40.0)) < 2.0, "{end:?}");
    // With a tail like that, the figure and the subject have nothing to do with each other.
    let mut wide = GrayImage::new(6000, 600);
    imageops::replace(&mut wide, &mask, 5000, 0);
    assert_eq!(compared(&tail(700.0), &wide, None).verdict, Verdict::NoFit);
}

#[test]
fn names_one_large_piece_that_is_wrong() {
    // A plinth is about a third of the outline, but the rest fits without it.
    let mut on_plinth = animal(0.0);
    on_plinth.append(&block(vec3(-32.0, -13.0, -12.0), vec3(32.0, 13.0, 1.0)));
    for (side, above) in [(20.0, 10.0), (60.0, 20.0), (-30.0, 25.0)] {
        for (figure, subject, kind) in
            [(&on_plinth, &animal(0.0), Kind::Extra), (&animal(0.0), &on_plinth, Kind::Missing)]
        {
            let (mask, camera) = shoot(subject, side, above);
            let result = compared(figure, &mask, None);
            let [plinth] = result.differences[..] else { panic!("{result:?}") };
            assert_eq!((result.verdict, plinth.kind), (Verdict::Differs, kind));
            assert!(plinth.size > 12.0 && plinth.on_figure.z < 5.0 && result.error < 1.5, "{result:?}");
            assert!(apart(&result.camera, &camera) < 1.0, "{result:?}");
        }
    }
}

#[test]
fn a_rough_match_is_unclear() {
    // Too long or too wide by so little that no single place stands out, but everything is a little wrong.
    for (side, above, by) in [(30.0, 10.0, vec3(1.1, 1.0, 1.0)), (0.0, 45.0, vec3(1.0, 1.2, 1.0))] {
        let (mask, _) = shoot(&animal(0.0), side, above);
        let mut figure = animal(0.0);
        figure.transform(Affine3A::from_scale(by));
        let result = compared(&figure, &mask, None);
        assert!(result.verdict == Verdict::NoFit && result.differences.is_empty(), "{result:?}");
    }
}

/// A cut-out of the animal where only a share of the looks at the photo has found the tip of its ear, `short` mm long.
fn faint_tip(short: f32, share: f32) -> GrayImage {
    let [mut mask, rest] = [0.0, short].map(|short| shoot(&animal(short), -20.0, 15.0).0);
    for (mask, rest) in mask.iter_mut().zip(rest.iter()) {
        *mask = (*rest).max((f32::from(*mask) * share) as u8);
    }
    mask
}

#[test]
fn what_only_some_looks_have_found_is_told_as_a_guess() {
    let guess = |share: f32, short: f32| {
        let result = compared(&animal(short), &faint_tip(3.0, share), FOCAL);
        assert_eq!(result.verdict, Verdict::Matches, "{result:?}");
        assert!(result.differences.iter().all(|d| !d.is_sure && (d.size - 3.0).abs() < 0.5), "{result:?}");
        result.differences.iter().map(|d| d.kind).collect::<Vec<_>>()
    };
    // If the figure lacks the tip, one look of four is enough. If it has the tip, most of them must have lost it.
    assert_eq!([0.3, 0.7].map(|share| guess(share, 3.0)), [[Kind::Missing], [Kind::Missing]]);
    assert_eq!([0.3, 0.7].map(|share| guess(share, 0.0)), [vec![Kind::Extra], vec![]]);
}

#[test]
fn a_place_is_told_only_once() {
    // The figure surely lacks 3 mm. Another 1.5 mm are faint.
    let result = compared(&animal(4.5), &faint_tip(1.5, 0.3), FOCAL);
    let [ear] = result.differences[..] else { panic!("{result:?}") };
    assert!(ear.is_sure && (ear.size - 3.0).abs() < 0.4, "{ear:?}");
}

#[test]
fn a_place_from_which_nothing_fits_does_not_count() {
    let animal = animal(0.0);
    let (mask, _) = shoot(&animal, -20.0, 15.0);
    let (figures, look) = (Figures::new(Figure::new(&animal).unwrap()), Look::new(&mask).unwrap());
    let hints = Hints::new(&PhotoOutline { mask: &mask, focal_35mm: None }, &look);
    let good = locate::locate(&figures, &look, &hints, &|| false)[0];
    let turn = glam::DQuat::from_rotation_y(0.5) * good.pose.turn;
    let bad = Fit { cost: 0.95 * good.cost, pose: Pose { turn, ..good.pose }, ..good };
    let verdict = |fits: &[Fit]| judge::judge(&figures.whole, &look, fits).unwrap().result.verdict;
    assert_eq!([verdict(&[bad]), verdict(&[bad, good])], [Verdict::NoFit, Verdict::Matches]);
}

#[test]
fn wrong_proportions_do_not_look_like_a_cropped_photo() {
    // A camera that points far past the subject sees it stretched, too.
    for (side, above) in [(0.0, 25.0), (0.0, 45.0), (180.0, 25.0)] {
        let (mask, _) = shoot(&animal(0.0), side, above);
        for longer in [1.1, 1.2] {
            let mut figure = animal(0.0);
            figure.transform(Affine3A::from_scale(vec3(longer, 1.0, 1.0)));
            let result = compared(&figure, &mask, FOCAL);
            // So far are both ends off at least, whatever the scale.
            let off = (longer - 1.0) * 70.0 / 4.0;
            assert!(result.verdict != Verdict::Matches || result.error > off, "{longer} {result:?}");
        }
    }
}

#[test]
fn a_small_subject_has_a_larger_error() {
    let (mask, _) = shoot(&animal(0.0), 20.0, 10.0);
    // The subject is only about 50 pixels wide.
    let small = imageops::thumbnail(&mask, SIZE.width / 10, SIZE.height / 10);
    let [large, small] = [&mask, &small].map(|mask| compared(&animal(0.0), mask, FOCAL));
    assert_eq!((large.verdict, small.verdict), (Verdict::Matches, Verdict::Matches));
    assert!(small.error > large.error + 0.5, "{} {}", small.error, large.error);
}

#[test]
fn a_tip_that_the_cut_out_may_have_lost_counts_as_error() {
    let ears = [0.0, 1.6].map(animal);
    let [whole, cut] = ears.each_ref().map(|figure| shoot(figure, 0.0, 15.0).0);
    let short = compared(&ears[1], &whole, FOCAL);
    assert!(short.differences.len() == 1 && short.differences[0].kind == Kind::Missing, "{short:?}");
    let long = compared(&ears[0], &cut, FOCAL);
    assert!(long.verdict == Verdict::Matches && long.error > 1.4, "{long:?}");
}

#[test]
fn another_figure_is_unclear() {
    let (mask, _) = shoot(&animal(0.0), 0.0, 10.0);
    let result = compared(&chair(0.0), &mask, None);
    assert!(result.verdict == Verdict::NoFit && result.differences.is_empty(), "{result:?}");
}

#[test]
fn a_photo_of_half_an_animal_is_unclear() {
    // The border of the photo cuts it off behind the front legs. The rest fits, but so would many other figures.
    let (mask, camera) = shoot(&animal(0.0), 0.0, 15.0);
    let border = camera.project(vec3(4.0, 0.0, 36.0)).unwrap().0.x as u32;
    let mask = imageops::crop_imm(&mask, border, 0, SIZE.width - border, SIZE.height).to_image();
    let result = compared(&animal(3.0), &mask, None);
    assert!(result.verdict == Verdict::NoFit && result.differences.is_empty(), "{result:?}");
}

#[test]
fn a_ball_does_no_harm() {
    // It looks the same from everywhere, so nobody knows whether these photos show two sides of it.
    let ball = egg(vec3(0.0, 0.0, 35.0), Vec3::splat(35.0));
    let masks = [0.0, 90.0].map(|side| shoot(&ball, side, 20.0).0);
    let photos = masks.each_ref().map(|mask| PhotoOutline { mask, focal_35mm: None });
    let result = compare(&ball, &photos, &|| false).unwrap();
    assert!(!result.depth_checked && result.photos.iter().all(|photo| photo.differences.is_empty()));
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let (mask, _) = shoot(&animal(0.0), 30.0, 15.0);
    let [one, many] = [1, 5].map(|threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| compared(&animal(3.0), &mask, FOCAL))
    });
    assert_eq!(format!("{one:?}"), format!("{many:?}"));
}

#[test]
fn bad_input_gives_an_error() {
    let figure = animal(0.0);
    let (good, _) = shoot(&figure, 0.0, 0.0);
    let compare = |figure: &Mesh, masks: &[&GrayImage]| {
        let photos: Vec<_> =
            masks.iter().map(|mask| PhotoOutline { mask, focal_35mm: Some(f32::NAN) }).collect();
        compare(figure, &photos, &|| false)
    };
    let empty = GrayImage::new(300, 200);
    let full = GrayImage::from_pixel(300, 200, Luma([255]));
    let nothing = GrayImage::new(0, 0);
    // Subjects of a single pixel.
    let [mut speck, mut tiny] = [&empty, &GrayImage::new(2, 1)].map(GrayImage::clone);
    speck.put_pixel(150, 100, Luma([255]));
    tiny.put_pixel(0, 0, Luma([255]));
    for bad in [&empty, &full, &nothing] {
        assert!(matches!(compare(&figure, &[&good, bad]), Err(CompareError::NoSubject(1))));
    }
    for answer in compare(&figure, &[&speck, &tiny]).unwrap().photos {
        assert!(!answer.verdict.is_clear() && answer.error < 90.0, "{answer:?}");
    }
    let points = Mesh::new(vec![Vec3::ZERO; 3], vec![[0, 1, 2]]);
    let endless = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::splat(f32::NAN)], vec![[0, 1, 2]]);
    for bad in [Mesh::default(), points, endless] {
        assert!(matches!(compare(&bad, &[&good]), Err(CompareError::NoFigure)));
    }
    assert!(compare(&figure, &[]).is_ok_and(|result| result.photos.is_empty() && !result.depth_checked));
}

#[test]
fn stops_when_asked() {
    let figure = animal(0.0);
    let (mask, _) = shoot(&figure, 0.0, 0.0);
    let stop = AtomicBool::new(false);
    // Says yes from the second question on.
    let stopped = || stop.swap(true, Relaxed);
    let result = compare(&figure, &[PhotoOutline { mask: &mask, focal_35mm: None }], &stopped);
    assert!(matches!(result, Err(CompareError::Stopped)));
}
