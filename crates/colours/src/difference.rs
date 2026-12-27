//! How different two colours look.

use miniaturist_geometry::{
    glam::{Mat3, Vec3, vec3},
    srgb::from_srgb,
};

use crate::Colour;

/// From light in sRGB's red, green and blue to the standard observer's X, Y and Z, by column.
const TO_XYZ: Mat3 = Mat3::from_cols(
    vec3(0.4124564, 0.2126729, 0.0193339),
    vec3(0.3575761, 0.7151522, 0.119192),
    vec3(0.1804375, 0.072175, 0.9503041),
);
/// White daylight (D65) in X, Y and Z.
const WHITE: Vec3 = vec3(0.95047, 1.0, 1.08883);

/// A colour in CIELAB: lightness from 0 to 100, from green to red, from blue to yellow.
pub(crate) fn lab(colour: Colour) -> Vec3 {
    lab_of(from_srgb(colour.0))
}

/// The same from amounts of light.
pub(crate) fn lab_of(light: Vec3) -> Vec3 {
    let share = (TO_XYZ * light / WHITE).to_array();
    let [x, y, z] = share.map(|share| {
        if share > 216.0 / 24389.0 { share.cbrt() } else { (24389.0 / 27.0 * share + 16.0) / 116.0 }
    });
    vec3(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

/// The amounts of light of a colour in CIELAB. A colour that no screen can show has some below 0 or above 1.
pub(crate) fn light_of(lab: Vec3) -> Vec3 {
    let y = (lab.x + 16.0) / 116.0;
    let share = [y + lab.y / 500.0, y, y - lab.z / 200.0].map(|it| {
        let cube = it.powi(3);
        if cube > 216.0 / 24389.0 { cube } else { (116.0 * it - 16.0) * 27.0 / 24389.0 }
    });
    TO_XYZ.inverse() * (Vec3::from(share) * WHITE)
}

/// How different two colours in CIELAB look: the standard formula CIEDE2000. 1 can just be seen side by side.
pub(crate) fn difference(one: Vec3, other: Vec3) -> f32 {
    /// 25 to the power of 7.
    const FAR: f32 = 6_103_515_625.0;
    let weight = |chroma: f32| (chroma.powi(7) / (chroma.powi(7) + FAR)).sqrt();
    let cos = |degrees: f32| degrees.to_radians().cos();

    // Greys are more alike than the coordinates say.
    let stretch = 1.5 - 0.5 * weight((one.y.hypot(one.z) + other.y.hypot(other.z)) / 2.0);
    let polar = |colour: Vec3| {
        let red = colour.y * stretch;
        (red.hypot(colour.z), colour.z.atan2(red).to_degrees().rem_euclid(360.0))
    };
    let ((chroma_1, hue_1), (chroma_2, hue_2)) = (polar(one), polar(other));
    let is_grey = chroma_1 * chroma_2 == 0.0;
    // The shorter way around the circle.
    let turn = if is_grey { 0.0 } else { (hue_2 - hue_1 + 180.0).rem_euclid(360.0) - 180.0 };
    let hue = if is_grey { hue_1 + hue_2 } else { (hue_1 + turn / 2.0).rem_euclid(360.0) };
    let (lightness, chroma) = ((one.x + other.x) / 2.0, (chroma_1 + chroma_2) / 2.0);

    let from_middle = (lightness - 50.0).powi(2);
    let by_hue = 1.0 - 0.17 * cos(hue - 30.0) + 0.24 * cos(2.0 * hue) + 0.32 * cos(3.0 * hue + 6.0)
        - 0.2 * cos(4.0 * hue - 63.0);
    let in_lightness = (other.x - one.x) / (1.0 + 0.015 * from_middle / (20.0 + from_middle).sqrt());
    let in_chroma = (chroma_2 - chroma_1) / (1.0 + 0.045 * chroma);
    let in_hue = 2.0 * (chroma_1 * chroma_2).sqrt() * (turn / 2.0).to_radians().sin()
        / (1.0 + 0.015 * chroma * by_hue);
    // Blue is a special case.
    let blue = 60.0 * (-((hue - 275.0) / 25.0).powi(2)).exp();
    let rotation = -blue.to_radians().sin() * 2.0 * weight(chroma);
    let square = in_lightness.powi(2) + in_chroma.powi(2) + in_hue.powi(2) + rotation * in_chroma * in_hue;
    square.max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pairs from the test data that Sharma, Wu and Dalal published with their notes on the formula.
    #[test]
    fn agrees_with_the_published_numbers() {
        let cases = [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, -1.0, 2.0], [50.0, 0.0, 0.0], 2.3669),
            ([50.0, 2.49, -0.001], [50.0, -2.49, 0.0009], 7.1792),
            ([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492),
            ([60.2574, -34.0099, 36.2677], [60.4626, -34.1751, 39.4387], 1.2644),
            ([22.7233, 20.0904, -46.694], [23.0331, 14.973, -42.5619], 2.0373),
            ([90.8027, -2.0831, 1.441], [91.1528, -1.6435, 0.0447], 1.4441),
        ];
        for (one, other, expected) in cases {
            let told = difference(Vec3::from(one), Vec3::from(other));
            assert!((told - expected).abs() < 1e-3, "{told}, not {expected}");
        }
    }

    #[test]
    fn a_colour_comes_back_from_cielab() {
        for colour in [[0; 3], [255; 3], [138, 90, 52], [3, 2, 1], [20, 200, 90]] {
            let light = from_srgb(colour);
            assert!(light_of(lab_of(light)).abs_diff_eq(light, 1e-4), "{colour:?}");
        }
    }

    #[test]
    fn white_is_light_and_has_no_hue() {
        assert!(lab(Colour([255; 3])).distance(vec3(100.0, 0.0, 0.0)) < 0.02);
        assert!(lab(Colour([0; 3])).length() < 1e-3);
    }
}
