//! Meshes with a skeleton, whose bones say where the points are.

use glam::{Affine3A, DMat4, Vec3, Vec3A};

use super::{
    File, MISSING, Places,
    json::{Primitive, Skin},
};
use crate::files::Fault;

impl File<'_> {
    /// How each bone of a skeleton moves the points. `None` if a bone isn't in the scene.
    pub fn bones(&self, skin: &Skin, places: &Places) -> Result<Option<Vec<Affine3A>>, Fault> {
        let places = skin.joints.iter().map(|joint| places.get(joint).copied());
        let Some(mut bones) = places.collect::<Option<Vec<_>>>() else { return Ok(None) };
        if let Some(binds) = skin.inverse_bind_matrices {
            let rows: Vec<u32> = (0..bones.len() as u32).collect();
            for (bone, bind) in bones.iter_mut().zip(self.rows(binds, 16)?.pick(&rows)?) {
                *bone *= Affine3A::from_mat4(DMat4::from_cols_array(&bind).as_mat4());
            }
        }
        Ok(Some(bones))
    }

    /// Where the bones put some points of a primitive that are at the given positions in the file.
    pub fn posed(
        &self,
        primitive: &Primitive,
        points: &[u32],
        positions: impl Iterator<Item = Vec3>,
        bones: &[Affine3A],
    ) -> Result<Vec<Vec3>, Fault> {
        let numbers = |name| self.rows(*primitive.attributes.get(name).ok_or(MISSING)?, 4);
        let (joints, weights) = (numbers("JOINTS_0")?, numbers("WEIGHTS_0")?);
        let pulls = joints.pick::<4>(points)?.zip(weights.pick::<4>(points)?);
        let posed = positions.zip(pulls).map(|(position, (joints, mut weights))| {
            // Some programs write no weight for a point that belongs to no bone.
            if weights == [0.0; 4] {
                weights[0] = 1.0;
            }
            let mut sum = Vec3A::ZERO;
            for (joint, weight) in joints.into_iter().zip(weights) {
                if weight != 0.0 {
                    let bone = bones.get(joint as usize).ok_or(MISSING)?;
                    sum += weight as f32 * bone.transform_point3a(position.into());
                }
            }
            Ok((sum / weights.iter().sum::<f64>() as f32).into())
        });
        posed.collect()
    }
}
