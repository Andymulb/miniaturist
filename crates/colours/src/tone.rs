//! The tone of a photo. AI models often give an animal far darker colours than its photo has, and too red ones. The photo shows
//! one side of it, so the app compares both there and corrects the colours of the whole model.
//!
//! First a curve lifts what is dark. It leaves white where it is, and black nearly so. Then each shade of the model shifts as the
//! places that have it differ from the photo. This depends on nothing but the shade. So it makes no seams, and a side that no
//! photo shows gets the same correction as the one it does.

use std::collections::BTreeMap;

use miniaturist_geometry::{
    Mesh,
    glam::{IVec3, Vec2, Vec3, vec3},
    picture::{Camera, PictureSize, draw},
    srgb::{from_srgb, to_srgb},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::difference::{lab_of, light_of};

/// Longest side of the pictures that are compared, in pixels.
const LONGEST: f32 = 900.0;
/// So far apart are the places in them that count, in pixels.
const STEP: usize = 3;
/// Both pictures are blurred over so many pixels, because the camera is never exact, and single hairs say nothing.
const BLUR: usize = 5;
/// How much of the surroundings has to belong to the subject. At its outline, the background mixes in.
const INSIDE: f32 = 0.97;
/// Where the photo has more light than this, it is burnt out and hardly says anything: so much less than another place.
const BURNT: f32 = 0.93;
const IF_BURNT: f32 = 1e-4;

/// How much of white's light the eye sees in red, green and blue.
const GREY: Vec3 = vec3(0.2126, 0.7152, 0.0722);
/// How many times as much light the curve gives, at most.
const MOST_LIFT: f32 = 4.0;
/// Of a colour with so little light, the curve lifts only half as much, and of a darker one still less. A photo seldom shows
/// enough of a black nose to hold it back otherwise, and it would turn grey.
const NEARLY_BLACK: f32 = 0.05;
/// Shades within so much in CIELAB are one.
const SHADE: f32 = 6.0;
/// A shade is corrected like those within about so much in CIELAB.
const REACH: f32 = 9.0;
/// A shade that the photo hardly shows shifts less: with so much of all places, by half.
const FEW: f32 = 0.01;
/// The largest shift: in lightness, from green to red and from blue to yellow. Lamps and the sky tint a photo mostly from blue
/// to yellow, so that is where it is trusted least.
const MOST_SHIFT: Vec3 = vec3(20.0, 16.0, 8.0);

/// What brings the colours of a raw model to the tone of the photo that it was made from. It never makes one darker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tone {
    /// How strong the curve is, see [`lifted`].
    lift: f32,
    shades: Vec<Shade>,
}

/// A shade that the photo shows. Colours in CIELAB.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Shade {
    /// In the raw model.
    own: Vec3,
    /// How the photo differs from it, once the curve has lifted it.
    shift: Vec3,
    /// How many of the places that count have it, from 0 to 1.
    share: f32,
}

/// A place that the photo shows, in amounts of light.
#[derive(Clone, Copy, Debug)]
struct Place {
    own: Vec3,
    photo: Vec3,
    weight: f32,
}

impl Tone {
    /// Compares a raw model with its photo. `colors` holds one colour for each point of the `model`, which stands where the
    /// `camera` saw it, and `photo` tells the colour at a place in the photo, or nothing beside the subject. None if they have
    /// no place in common.
    pub fn measure(
        model: &Mesh,
        colors: &[[u8; 3]],
        camera: &Camera,
        photo: impl Fn(Vec2) -> Option<[u8; 3]> + Sync,
    ) -> Option<Self> {
        let places = places(model, colors, camera, photo)?;
        (!places.is_empty()).then(|| Self::of(places))
    }

    fn of(mut places: Vec<Place>) -> Self {
        let own = lightness(&places, |place| place.own);
        // A photo that is darker than the model was taken in bad light. It still says something about the hues.
        let times = least(20.0, |times| lightness(&places, |place| place.photo * times) >= own);
        if lightness(&places, |place| place.photo) < own {
            places.iter_mut().for_each(|place| place.photo *= times);
        }
        let in_photo = lightness(&places, |place| place.photo);
        let lift = least(MOST_LIFT, |lift| lightness(&places, |place| lifted(place.own, lift)) >= in_photo);

        let mut shades = BTreeMap::<[i32; 3], Vec<(Vec3, Vec3, f32)>>::new();
        for &Place { own, photo, weight } in &places {
            let shift = lab_of(photo) - lab_of(lifted(own, lift));
            let own = lab_of(own);
            let shade: IVec3 = (own / SHADE).round().as_ivec3();
            shades.entry(shade.to_array()).or_default().push((own, shift, weight));
        }
        let all: f32 = places.iter().map(|place| place.weight).sum();
        let shade = |its: Vec<(Vec3, Vec3, f32)>| Shade {
            own: its.iter().map(|it| it.0).sum::<Vec3>() / its.len() as f32,
            shift: Vec3::from(
                [0, 1, 2].map(|part| middle(its.iter().map(|it| (it.1[part], it.2)).collect())),
            ),
            share: its.iter().map(|it| it.2).sum::<f32>() / all,
        };
        Self { lift, shades: shades.into_values().map(shade).collect() }
    }

    /// Brings colours in sRGB to the tone of the photo.
    pub fn on(&self, colors: &[[u8; 3]]) -> Vec<[u8; 3]> {
        colors.par_iter().map(|&color| to_srgb(self.shifted(lab_of(from_srgb(color)), 1.0))).collect()
    }

    /// The same for a marking that looks for its filament, in CIELAB. How light the photo is at single places counts for no
    /// filament: a sheen would make a black mane brown.
    pub(crate) fn on_marking(&self, colour: Vec3) -> Vec3 {
        lab_of(self.shifted(colour, 0.0))
    }

    /// Amounts of light for a colour in CIELAB. `lightness` tells how much the shift of the lightness counts.
    fn shifted(&self, own: Vec3, lightness: f32) -> Vec3 {
        let (mut sum, mut all) = (Vec3::ZERO, FEW);
        for shade in &self.shades {
            let far = own.distance_squared(shade.own);
            let weight = shade.share * (-far / (2.0 * REACH * REACH)).exp();
            sum += shade.shift * weight;
            all += weight;
        }
        let shift = (sum / all).clamp(-MOST_SHIFT, MOST_SHIFT) * vec3(lightness, 1.0, 1.0);
        let new = lab_of(lifted(light_of(own), self.lift)) + shift;
        light_of(new.with_x(new.x.max(own.x))).clamp(Vec3::ZERO, Vec3::ONE)
    }
}

/// How light the places are on average, from 0 to 100.
fn lightness(places: &[Place], colour: impl Fn(&Place) -> Vec3) -> f32 {
    let sum: f32 = places.iter().map(|place| place.weight * lab_of(colour(place)).x).sum();
    sum / places.iter().map(|place| place.weight).sum::<f32>()
}

/// Gives what is dark up to so many times as much light. White stays, and what is nearly black gets little.
fn lifted(light: Vec3, times: f32) -> Vec3 {
    let grey = light.dot(GREY).clamp(0.0, 1.0);
    let more = (times - 1.0) * grey / (grey + NEARLY_BLACK);
    light * (1.0 + more) / (1.0 + more * grey)
}

/// The smallest factor from 1 to `most` that is enough, or `most`.
fn least(most: f32, is_enough: impl Fn(f32) -> bool) -> f32 {
    let [mut low, mut high] = [0.0, most.ln()];
    for _ in 0..20 {
        let middle = f32::midpoint(low, high);
        if is_enough(middle.exp()) { high = middle } else { low = middle }
    }
    f32::midpoint(low, high).exp()
}

/// The value with half of the weight below it.
fn middle(mut values: Vec<(f32, f32)>) -> f32 {
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = values.iter().map(|it| it.1).sum::<f32>() / 2.0;
    let mut sum = 0.0;
    let found = values.iter().find(|(_, weight)| {
        sum += weight;
        sum >= half
    });
    found.or(values.last()).map_or(0.0, |it| it.0)
}

/// Draws the model as the photo shows it, without light and shadow, and looks at the same places in both.
fn places(
    model: &Mesh,
    colors: &[[u8; 3]],
    camera: &Camera,
    photo: impl Fn(Vec2) -> Option<[u8; 3]> + Sync,
) -> Option<Vec<Place>> {
    let corners: Vec<Vec2> = model.positions.iter().filter_map(|&at| Some(camera.project(at)?.0)).collect();
    let low = corners.iter().copied().fold(Vec2::INFINITY, Vec2::min);
    let extent = corners.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max) - low;
    if !(extent.min_element() > 0.0 && extent.is_finite()) {
        return None;
    }
    let scale = LONGEST / extent.max_element();
    let near = Camera { focal: camera.focal * scale, center: (camera.center - low) * scale, ..*camera };
    let [width, height] = (extent * scale).ceil().to_array().map(|length| length as usize);
    let size = PictureSize { width: width as u32, height: height as u32 };
    let triangles = draw(model, &near, size).triangle;

    // Of each pixel its colours in the photo and in the model, and 1 if both show the subject there.
    let parts = scale.recip().ceil().clamp(1.0, 12.0) as u32;
    let pixel = |(i, &triangle): (usize, &u32)| {
        let corner = Vec2::new((i % width) as f32, (i / width) as f32);
        let part = |k: u32| {
            let part = Vec2::new((k % parts) as f32 + 0.5, (k / parts) as f32 + 0.5) / parts as f32;
            photo(low + (corner + part) / scale).map(from_srgb)
        };
        let seen: Vec<Vec3> = (0..parts * parts).filter_map(part).collect();
        let is_there = triangle != u32::MAX && 2 * seen.len() >= (parts * parts) as usize && !seen.is_empty();
        if !is_there {
            return [Vec3::ZERO; 3];
        }
        let own = model.triangles[triangle as usize].map(|point| from_srgb(colors[point as usize]));
        [seen.iter().sum::<Vec3>() / seen.len() as f32, own.iter().sum::<Vec3>() / 3.0, Vec3::ONE]
    };
    let pixels: Vec<[Vec3; 3]> = triangles.par_iter().enumerate().map(pixel).collect();
    let is_there: Vec<Vec3> = pixels.iter().map(|it| it[2]).collect();
    // The mean of what is there around each pixel.
    let shares = blurred(is_there.clone(), width);
    let mean = |of: usize| -> Vec<Vec3> {
        let sums = blurred(pixels.iter().map(|it| it[of]).collect(), width);
        sums.into_iter().zip(&shares).map(|(sum, share)| sum / share.max(Vec3::splat(1e-3))).collect()
    };
    let (in_photo, own) = (mean(0), mean(1));

    let rows = (0..height).step_by(STEP);
    let places = rows.flat_map(|y| (0..width).step_by(STEP).map(move |x| y * width + x));
    let places = places.filter(|&i| is_there[i].x > 0.0 && shares[i].x > INSIDE).map(|i| {
        let weight = if in_photo[i].max_element() > BURNT { IF_BURNT } else { 1.0 };
        Place { own: own[i], photo: in_photo[i], weight }
    });
    Some(places.collect())
}

/// Three times the mean over [`BLUR`] pixels to each side, which is nearly a bell curve. Beside the picture there is nothing.
fn blurred(mut values: Vec<Vec3>, width: usize) -> Vec<Vec3> {
    let height = values.len() / width;
    let line = |of: &(dyn Fn(usize) -> Vec3 + Sync), length: usize| -> Vec<Vec3> {
        let mut sums = vec![Vec3::ZERO.as_dvec3()];
        (0..length).for_each(|i| sums.push(sums[i] + of(i).as_dvec3()));
        let mean = |i: usize| sums[(i + BLUR + 1).min(length)] - sums[i.saturating_sub(BLUR)];
        (0..length).map(|i| (mean(i) / (2 * BLUR + 1) as f64).as_vec3()).collect()
    };
    for _ in 0..3 {
        values = values.par_chunks(width).flat_map_iter(|row| line(&|x| row[x], width)).collect();
        let columns: Vec<Vec<Vec3>> =
            (0..width).into_par_iter().map(|x| line(&|y| values[y * width + x], height)).collect();
        values = (0..values.len()).map(|i| columns[i % width][i / width]).collect();
    }
    values
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::picture::Camera;
    use rayon::ThreadPoolBuilder;

    use super::*;
    use crate::{Colour, ColourName, difference};

    const SIZE: PictureSize = PictureSize { width: 400, height: 400 };
    /// An AI model's coat, legs and nose, and the same on the photo.
    const DARK: [[u8; 3]; 3] = [[72, 34, 24], [104, 70, 58], [22, 20, 20]];
    const IN_PHOTO: [[u8; 3]; 3] = [[142, 100, 70], [205, 190, 170], [30, 28, 28]];

    /// A wall of 60 x 60 mm with one colour for each third, from left to right.
    fn wall(colors: [[u8; 3]; 3]) -> Mesh {
        let at = |i: u32| vec3((i % 61) as f32 - 30.0, 0.0, (i / 61) as f32);
        let mut mesh = Mesh::new((0..61 * 61).map(at).collect(), Vec::new());
        for i in (0..60 * 61).filter(|i| i % 61 < 60) {
            mesh.triangles.extend([[i, i + 1, i + 62], [i, i + 62, i + 61]]);
        }
        mesh.colors = (0..61 * 61).map(|i| colors[(i % 61 / 21) as usize]).collect();
        mesh
    }

    /// How different two colours look, see [`difference::difference`].
    fn difference(one: [u8; 3], other: [u8; 3]) -> f32 {
        difference::difference(lab(one), lab(other))
    }

    /// The tone of a wall that has other colours on the photo.
    fn tone(own: [[u8; 3]; 3], in_photo: [[u8; 3]; 3]) -> Tone {
        tone_at(own, |x| Some(in_photo[usize::from(x > -9.5) + usize::from(x > 11.5)]))
    }

    /// The same with a photo that tells its colour so many mm to the right of the middle, or nothing beside the subject.
    fn tone_at(own: [[u8; 3]; 3], in_photo: impl Fn(f32) -> Option<[u8; 3]> + Sync) -> Tone {
        let wall = wall(own);
        let camera = Camera::around(wall.bounds().unwrap(), 0.0, 0.0, SIZE);
        let [left, right] = [-30.0, 30.0].map(|x| camera.project(vec3(x, 0.0, 30.0)).unwrap().0.x);
        let photo = |at: Vec2| in_photo(60.0 * (at.x - left) / (right - left) - 30.0);
        Tone::measure(&wall, &wall.colors, &camera, photo).unwrap()
    }

    fn lab(color: [u8; 3]) -> Vec3 {
        lab_of(from_srgb(color))
    }

    #[test]
    fn a_dark_model_gets_the_tone_of_its_photo() {
        let toned = tone(DARK, IN_PHOTO).on(&DARK);
        for (part, (&new, wanted)) in toned.iter().zip(IN_PHOTO).enumerate() {
            let [now, before] = [new, DARK[part]].map(|color| difference(color, wanted));
            assert!(now < 0.4 * before || now < 5.0, "{part}: {new:?} is {now} from the photo, was {before}");
        }
    }

    #[test]
    fn black_and_white_stay() {
        let tone = tone(DARK, IN_PHOTO);
        assert!(tone.lift > 1.5, "{}", tone.lift);
        for color in [[0; 3], [255; 3]] {
            let new = tone.on(&[color])[0];
            assert!(difference(new, color) < 3.0, "{color:?} became {new:?}");
        }
    }

    #[test]
    fn a_dark_nose_gets_no_grey_filament() {
        // The photo shows only the coat, which the model has far too dark.
        let tone = tone([DARK[0]; 3], [[205, 160, 120]; 3]);
        assert!(tone.lift > 3.9, "{}", tone.lift);
        for own in [[38; 3], [48; 3]] {
            let marking = tone.on_marking(lab(own));
            let name = ColourName::nearest(Colour(to_srgb(light_of(marking))));
            assert!(
                matches!(name, ColourName::Black | ColourName::DarkBrown),
                "{own:?} became {marking}, {name:?}"
            );
        }
    }

    #[test]
    fn what_the_photo_does_not_show_keeps_its_hue() {
        let tone = tone(DARK, IN_PHOTO);
        let own = lab([40, 60, 140]);
        let curve_alone = lab_of(lifted(light_of(own), tone.lift));
        assert!(lab_of(tone.shifted(own, 1.0)).distance(curve_alone) < 0.5);
    }

    #[test]
    fn burnt_spots_and_the_outline_tell_nothing() {
        let (own, coat) = ([100, 70, 50], IN_PHOTO[0]);
        let good = tone([own; 3], [coat; 3]);
        let burnt = tone_at([own; 3], |x| Some(if x > 10.0 { [255; 3] } else { coat }));
        // A thin leg. Along its outline, the meadow mixes in.
        let leg = |x: f32| if x.abs() < 1.6 { coat } else { [90, 220, 90] };
        let leg = tone_at([own; 3], |x| (x.abs() < 2.0).then(|| leg(x)));
        for other in [burnt, leg] {
            let [wanted, told] = [&good, &other].map(|tone| tone.on_marking(lab(own)));
            assert!(told.distance(wanted) < 1.5, "{told}, not {wanted}");
        }
    }

    #[test]
    fn a_yellow_lamp_tints_only_a_little() {
        let grey = [120; 3];
        let tone = tone([grey; 3], [[190, 110, 0]; 3]);
        let change = lab_of(tone.shifted(lab(grey), 1.0)) - lab_of(lifted(from_srgb(grey), tone.lift));
        assert!((change.z - MOST_SHIFT.z).abs() < 0.1, "{change}");
    }

    #[test]
    fn a_dark_photo_takes_out_no_colour() {
        // The same colours in a sixth of the light.
        let dark = IN_PHOTO.map(|color| to_srgb(from_srgb(color) / 6.0));
        for (color, new) in IN_PHOTO.into_iter().zip(tone(IN_PHOTO, dark).on(&IN_PHOTO)) {
            assert!(difference(color, new) < 3.0, "{color:?} became {new:?}");
        }
    }

    #[test]
    fn a_dark_photo_darkens_nothing() {
        let tone = tone(IN_PHOTO, DARK);
        for (color, new) in IN_PHOTO.into_iter().zip(tone.on(&IN_PHOTO)) {
            let [before, after] = [color, new].map(|color| lab(color).x);
            assert!(after > before - 0.5, "{color:?} became {new:?}");
        }
    }

    #[test]
    fn a_model_like_its_photo_stays() {
        for (color, new) in IN_PHOTO.into_iter().zip(tone(IN_PHOTO, IN_PHOTO).on(&IN_PHOTO)) {
            assert!(difference(color, new) < 1.0, "{color:?} became {new:?}");
        }
    }

    #[test]
    fn a_sheen_on_the_photo_makes_no_marking_lighter() {
        // The nose shines, and everything else is as light as before.
        let shiny = [IN_PHOTO[0], IN_PHOTO[1], [110, 108, 108]];
        let tone = tone(IN_PHOTO, shiny);
        let own = lab(IN_PHOTO[2]);
        let [all, marking] = [lab_of(tone.shifted(own, 1.0)), tone.on_marking(own)].map(|new| new.x - own.x);
        assert!(all > 12.0 && marking < 0.6 * all, "{all} in full colour, {marking} as a marking");
    }

    #[test]
    fn nothing_in_common_tells_nothing() {
        let wall = wall(DARK);
        let camera = Camera::around(wall.bounds().unwrap(), 0.0, 0.0, SIZE);
        assert_eq!(Tone::measure(&wall, &wall.colors, &camera, |_| None), None);
        assert_eq!(Tone::measure(&Mesh::default(), &[], &camera, |_| Some([90; 3])), None);
    }

    #[test]
    fn one_thread_finds_the_same() {
        let alone = ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        assert_eq!(alone.install(|| tone(DARK, IN_PHOTO)), tone(DARK, IN_PHOTO));
    }
}
