//! Colours of points. glTF multiplies the colour of the material, the point's own colour and a picture, all of them as
//! amounts of light.

use glam::{DVec2, DVec3, Vec3};
use image::RgbImage;

use super::{
    File, MISSING,
    json::{Appearance, Primitive, Sampler, TextureUse, Wrap},
};
use crate::{
    files::Fault,
    srgb::{from_srgb, to_srgb},
};

/// Where the file of a picture begins in the binary data, and how long it is.
type Place = (usize, usize);

/// The latest picture and its place.
pub type Picture = Option<(Place, RgbImage)>;

impl File<'_> {
    pub fn has_color(&self, part: &Primitive) -> bool {
        part.attributes.contains_key("COLOR_0")
            || self.texture(part).is_some()
            || self.tint(part) != Vec3::ONE
    }

    /// The colours of some points of a primitive.
    pub fn colors(
        &self,
        part: &Primitive,
        points: &[u32],
        latest: &mut Picture,
    ) -> Result<Vec<[u8; 3]>, Fault> {
        let mut lights = vec![self.tint(part); points.len()];
        if let Some(&colors) = part.attributes.get("COLOR_0") {
            for (light, color) in lights.iter_mut().zip(self.rows(colors, 3)?.pick(points)?) {
                *light *= DVec3::from(color).as_vec3();
            }
        }
        if let Some(texture) = self.texture(part) {
            let places = self.rows(*part.attributes.get(&texture.places()).ok_or(MISSING)?, 2)?;
            let Sampler { wrap_s, wrap_t } = self.sampler(texture);
            let picture = self.picture(texture.index, latest)?;
            for (light, place) in lights.iter_mut().zip(places.pick(points)?) {
                let DVec2 { x, y } = texture.shift(place.into());
                let (x, y) = (pixel(x, picture.width(), wrap_s), pixel(y, picture.height(), wrap_t));
                *light *= from_srgb(picture.get_pixel(x, y).0);
            }
        }
        Ok(lights.into_iter().map(to_srgb).collect())
    }

    fn appearance(&self, part: &Primitive) -> Option<&Appearance> {
        Some(&self.json.materials.get(part.material?)?.pbr_metallic_roughness)
    }

    pub fn texture(&self, part: &Primitive) -> Option<&TextureUse> {
        self.appearance(part)?.base_color_texture.as_ref()
    }

    fn sampler(&self, texture: &TextureUse) -> Sampler {
        let sampler = self.json.textures.get(texture.index).and_then(|texture| texture.sampler);
        sampler.and_then(|sampler| self.json.samplers.get(sampler)).copied().unwrap_or_default()
    }

    /// Colour of the material.
    fn tint(&self, part: &Primitive) -> Vec3 {
        let factor = self.appearance(part).and_then(|appearance| appearance.base_color_factor);
        factor.map_or(Vec3::ONE, |[red, green, blue, _]| Vec3::new(red, green, blue))
    }

    /// The place of the picture on a part. Any number of textures and images can share one.
    pub fn picture_of(&self, part: &Primitive) -> Option<Place> {
        Some(self.picture_file(self.texture(part)?.index).ok()?.0)
    }

    fn picture<'a>(&self, texture: usize, latest: &'a mut Picture) -> Result<&'a RgbImage, Fault> {
        let (place, bytes) = self.picture_file(texture)?;
        let picture = match latest.take() {
            Some(picture) if picture.0 == place => picture,
            _ => {
                let picture = image::load_from_memory(bytes)
                    .map_err(|error| format!("its texture is damaged: {error}"))?;
                (place, picture.into_rgb8())
            }
        };
        Ok(&latest.insert(picture).1)
    }

    fn picture_file(&self, texture: usize) -> Result<(Place, &[u8]), Fault> {
        let texture = self.json.textures.get(texture).ok_or(MISSING)?;
        let image = texture.image().ok_or("its texture isn't a PNG, JPEG or WebP picture")?;
        let image = self.json.images.get(image).ok_or(MISSING)?;
        let (view, bytes) = self.view(image.buffer_view.ok_or("its texture is in another file")?)?;
        Ok(((view.byte_offset, view.byte_length), bytes))
    }
}

/// The pixel at a place that runs from 0 to 1 across the picture.
fn pixel(place: f64, size: u32, wrap: Wrap) -> u32 {
    let place = match wrap {
        Wrap::Repeated if !(0.0..=1.0).contains(&place) => place - place.floor(),
        Wrap::Mirrored => 1.0 - (place.rem_euclid(2.0) - 1.0).abs(),
        _ => place,
    };
    // Whatever is below or above the picture becomes its first or last pixel.
    ((place * f64::from(size)) as u32).min(size - 1)
}
