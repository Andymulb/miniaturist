//! Hands bodies to the library.

use std::collections::BTreeSet;

use manifold_rust::{
    edge_op::remove_degenerates,
    impl_mesh::{ManifoldImpl, reserve_ids},
    linalg::{IVec3, cross, dot, normalize},
    manifold::Manifold,
    types::{Relation, TriRef},
};

use super::{NOT_FINITE, SolidError, exact};
use crate::{Mesh, Surface};

/// Hands a mesh to the library. This does the same as the library's own `from_mesh_glp`, except for the flat faces, and
/// it turns a body that is inside out.
pub(super) fn import(mesh: &Mesh) -> Result<Manifold, SolidError> {
    import_as(mesh, new_id())
}

/// A number that the library gives to no other body.
pub(super) fn new_id() -> i32 {
    reserve_ids(1) as i32
}

/// The same with an id by which one finds the triangles of this body in a result.
pub(super) fn import_as(mesh: &Mesh, id: i32) -> Result<Manifold, SolidError> {
    import_pieces(mesh, |_| id)
}

/// The same with an id for each triangle.
pub(super) fn import_pieces(mesh: &Mesh, id_of: impl Fn(usize) -> i32) -> Result<Manifold, SolidError> {
    let refuse = |reason: &str| Err(SolidError::NotClosed(reason.into()));
    if !mesh.positions.iter().all(|p| p.is_finite()) {
        return refuse(NOT_FINITE);
    }
    if mesh.triangles.as_flattened().iter().any(|&point| point as usize >= mesh.positions.len()) {
        return refuse("a triangle refers to a point that doesn't exist");
    }
    let inside_out = mesh.volume() < 0.0;
    let (triangles, sources): (Vec<IVec3>, Vec<TriRef>) = mesh
        .triangles
        .iter()
        .enumerate()
        .filter(|(_, [a, b, c])| a != b && b != c && c != a)
        .map(|(index, &[a, b, c])| {
            let [a, b, c] = if inside_out { [a, c, b] } else { [a, b, c] }.map(|point| point as i32);
            let id = id_of(index);
            (IVec3::new(a, b, c), TriRef { mesh_id: id, original_id: id, face_id: -1, coplanar_id: -1 })
        })
        .unzip();
    let ids: BTreeSet<i32> = sources.iter().map(|source| source.original_id).collect();

    let mut shape = ManifoldImpl::new();
    shape.vert_pos = mesh.positions.iter().map(exact).collect();
    shape.mesh_relation.tri_ref = sources;
    for id in ids {
        shape.mesh_relation.mesh_id_transform.insert(id, Relation { original_id: id, ..Default::default() });
    }
    shape.create_halfedges(&triangles, &[]);
    if !shape.is_manifold() {
        let Surface { open_edges, crowded_edges, flipped_edges } = mesh.surface();
        return refuse(&format!(
            "{open_edges} open, {crowded_edges} crowded and {flipped_edges} flipped edges"
        ));
    }
    shape.calculate_bbox();
    shape.set_epsilon(0.0, true);
    find_flat_faces(&mut shape);
    remove_degenerates(&mut shape, 0);
    shape.remove_unreferenced_verts();
    shape.sort_geometry();
    Ok(Manifold::from_impl(shape))
}

/// Finds out which triangles form a flat face together, to within the tolerance of the shape. By that, the library knows
/// which points are superfluous.
///
/// The library's own function for this doesn't look at the side to which a triangle faces. At a slit or a wall that is
/// thinner than the tolerance, it takes both sides for one face. Other steps then see triangles that face the wrong way,
/// and by putting them right they cut off whole pieces of the body. So here, such a triangle is a face of its own.
/// The C++ original does it right since version 4, so this can go once the library has caught up.
pub(super) fn find_flat_faces(shape: &mut ManifoldImpl) {
    shape.set_normals_and_coplanar();
    for triangle in 0..shape.num_tri() {
        if shape.halfedge[3 * triangle].start_vert < 0 {
            continue; // It lay exactly on another one, so the library has removed both.
        }
        let [a, b, c] =
            [0, 1, 2].map(|i| shape.vert_pos[shape.halfedge[3 * triangle + i].start_vert as usize]);
        let normal = cross(b - a, c - a);
        if dot(normal, shape.face_normal[triangle]) < 0.0 {
            shape.face_normal[triangle] = normalize(normal);
            shape.mesh_relation.tri_ref[triangle].coplanar_id = triangle as i32;
        }
    }
}
