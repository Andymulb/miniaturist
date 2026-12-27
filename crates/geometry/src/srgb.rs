//! sRGB, the usual way to store colours. Light has to be added and multiplied as amounts of light.

use std::sync::LazyLock;

use glam::Vec3;

/// Amount of light for each step of a channel.
static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|step| {
        let share = step as f32 / 255.0;
        if share <= 0.04045 { share / 12.92 } else { ((share + 0.055) / 1.055).powf(2.4) }
    })
});

/// The amounts of light of a colour, from 0 to 1.
pub fn from_srgb(color: [u8; 3]) -> Vec3 {
    color.map(|step| LIGHT[usize::from(step)]).into()
}

/// The colour for amounts of light from 0 to 1.
pub fn to_srgb(light: Vec3) -> [u8; 3] {
    light.to_array().map(|light| {
        let share = if light <= 0.0031308 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
        (share * 255.0).round() as u8
    })
}
