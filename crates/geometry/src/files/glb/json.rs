//! The JSON part of a glTF file, as far as the app needs it. Things refer to each other by their number in these lists,
//! counted from 0.

use std::collections::HashMap;

use glam::{Affine3A, DVec2, Mat4, Quat, Vec3};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::Value;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Gltf {
    pub scene: usize,
    pub scenes: Vec<Scene>,
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub skins: Vec<Skin>,
    pub accessors: Vec<Accessor>,
    pub buffer_views: Vec<BufferView>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub samplers: Vec<Sampler>,
    pub images: Vec<Image>,
    pub extensions_required: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub nodes: Vec<usize>,
}

/// A place for a mesh and for more nodes, relative to the node above.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Node {
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub children: Vec<usize>,
    pub extensions: NodeExtensions,
    /// For this use of the mesh, instead of the mesh's own weights.
    pub weights: Option<Vec<f32>>,
    matrix: Option<Mat4>,
    scale: Option<Vec3>,
    rotation: Quat,
    translation: Vec3,
}

#[derive(Default, Deserialize)]
pub struct NodeExtensions {
    #[serde(rename = "EXT_mesh_gpu_instancing")]
    pub copies: Option<IgnoredAny>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Mesh {
    pub primitives: Vec<Primitive>,
    /// How much of each of its other shapes, such as a smile, is mixed in.
    pub weights: Vec<f32>,
}

/// The bones that move a mesh.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Skin {
    /// The nodes that are the bones.
    pub joints: Vec<usize>,
    /// The accessor with a matrix for each bone, from the coordinates of the mesh to those of the bone.
    pub inverse_bind_matrices: Option<usize>,
}

/// Triangles with the same material.
#[derive(Deserialize)]
pub struct Primitive {
    /// The accessor for each thing known about a point, such as "POSITION".
    pub attributes: HashMap<String, usize>,
    /// The accessor with the points of the corners. Without one, every point is a corner.
    pub indices: Option<usize>,
    pub material: Option<usize>,
    mode: Option<u32>,
}

/// Says where in a buffer view numbers are and which type they have.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessor {
    pub buffer_view: Option<usize>,
    #[serde(default)]
    pub byte_offset: usize,
    pub component_type: u32,
    pub count: usize,
    #[serde(rename = "type")]
    pub shape: String,
    #[serde(default)]
    pub normalized: bool,
    pub sparse: Option<IgnoredAny>,
}

/// A range of the binary data.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferView {
    pub buffer: usize,
    #[serde(default)]
    pub byte_offset: usize,
    pub byte_length: usize,
    /// Bytes from one row to the next, or 0 if the rows follow each other without gaps.
    #[serde(default)]
    pub byte_stride: u8,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Material {
    pub pbr_metallic_roughness: Appearance,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Appearance {
    pub base_color_factor: Option<[f32; 4]>,
    pub base_color_texture: Option<TextureUse>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureUse {
    pub index: usize,
    #[serde(default)]
    tex_coord: usize,
    #[serde(default)]
    extensions: TextureExtensions,
}

#[derive(Default, Deserialize)]
struct TextureExtensions {
    #[serde(rename = "KHR_texture_transform")]
    shift: Option<TextureShift>,
}

/// Moves the places in the picture that belong to the points.
#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct TextureShift {
    offset: DVec2,
    rotation: f64,
    scale: DVec2,
    tex_coord: Option<usize>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Texture {
    pub sampler: Option<usize>,
    source: Option<usize>,
    extensions: Value,
}

/// What is beyond the edges of a picture, sideways and up.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sampler {
    pub wrap_s: Wrap,
    pub wrap_t: Wrap,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(from = "u32")]
pub enum Wrap {
    #[default]
    Repeated,
    Mirrored,
    /// The colour of the edge goes on.
    Edge,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Image {
    pub buffer_view: Option<usize>,
}

impl Node {
    pub fn place(&self) -> Affine3A {
        if let Some(matrix) = self.matrix {
            return Affine3A::from_mat4(matrix);
        }
        Affine3A::from_scale_rotation_translation(
            self.scale.unwrap_or(Vec3::ONE),
            self.rotation,
            self.translation,
        )
    }
}

impl Primitive {
    pub fn points(&self) -> Option<usize> {
        self.attributes.get("POSITION").copied()
    }

    /// 4 for separate triangles, 5 for strips, 6 for fans; everything else has no triangles.
    pub fn mode(&self) -> u32 {
        self.mode.unwrap_or(4)
    }
}

impl Default for TextureShift {
    fn default() -> Self {
        Self { offset: DVec2::ZERO, rotation: 0.0, scale: DVec2::ONE, tex_coord: None }
    }
}

impl From<u32> for Wrap {
    fn from(number: u32) -> Self {
        match number {
            33071 => Self::Edge,
            33648 => Self::Mirrored,
            _ => Self::Repeated,
        }
    }
}

impl TextureUse {
    /// The attribute with the places in the picture that belong to the points.
    pub fn places(&self) -> String {
        let shifted = self.extensions.shift.as_ref().and_then(|shift| shift.tex_coord);
        format!("TEXCOORD_{}", shifted.unwrap_or(self.tex_coord))
    }

    /// Where a place from the file really is.
    pub fn shift(&self, place: DVec2) -> DVec2 {
        let Some(shift) = &self.extensions.shift else { return place };
        shift.offset + DVec2::from_angle(-shift.rotation).rotate(shift.scale * place)
    }
}

impl Texture {
    /// WebP pictures are named in an extension.
    pub fn image(&self) -> Option<usize> {
        let webp = self.extensions["EXT_texture_webp"]["source"].as_u64();
        webp.map(|image| image as usize).or(self.source)
    }
}
