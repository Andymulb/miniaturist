//! Exact work on closed bodies: joining, cutting, simplifying.
//!
//! What these functions return is closed, and it is still closed after it was written to a file and read again.
//! They look at the shape alone: colours are dropped.

mod import;
#[cfg(test)]
mod tests;
mod twins;

use std::iter::repeat_n;

use glam::Vec3;
use manifold_rust::{edge_op::simplify_topology, linalg, manifold::Manifold, types::Error};

use crate::Mesh;
use import::{find_flat_faces, import, import_as, import_pieces, new_id};
use twins::{resolution, separate_twins};

/// Why a body could not be worked on.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum SolidError {
    /// The surface isn't closed or has broken coordinates, so there is no inside.
    #[error("the mesh isn't closed: {0}")]
    NotClosed(String),
    /// Nothing is left.
    #[error("nothing is left of the body")]
    Empty,
}

/// Step in mm of the grid on which every point of a joined, cut or simplified body gets a place of its own. It is far
/// below what a printer can do and ten times what f32 can tell apart at 100 mm, so turning the body hardly ever brings
/// two points together again.
const STEP: f64 = 1e-4;

const NOT_FINITE: &str = "a coordinate isn't a finite number";

/// Joins closed bodies into one mesh without inner walls. Colours are dropped.
///
/// Bodies that touch in a face become one. A body may cross itself; its crossings stay as they are.
pub fn union(bodies: &[&Mesh]) -> Result<Mesh, SolidError> {
    union_with_sources(bodies).map(|(mesh, _)| mesh)
}

/// The same as [`union`], and for each triangle of the result the index of the body that this bit of surface was part of.
pub fn union_with_sources(bodies: &[&Mesh]) -> Result<(Mesh, Vec<usize>), SolidError> {
    let ids: Vec<i32> = bodies.iter().map(|_| new_id()).collect();
    let mut parts =
        bodies.iter().zip(&ids).map(|(body, &id)| import_as(body, id)).collect::<Result<Vec<_>, _>>()?;
    // The figure, which has nearly all triangles, comes last, so that it's worked on only once.
    parts.sort_by_key(Manifold::num_tri);
    // The library's "robust" engine would clean up crossings, but takes several times as long and leaves dozens of tiny
    // bubbles where a figure crosses itself.
    let joined = parts.into_iter().reduce(|joined, part| joined.union(&part)).ok_or(SolidError::Empty)?;
    let (mut mesh, origins) = export(&joined)?;
    separate_twins(&mut mesh, STEP);
    let source = |origin| ids.iter().position(|&id| id == origin).expect("every triangle comes from a body");
    let sources = origins.into_iter().flat_map(|(origin, count)| repeat_n(source(origin), count)).collect();
    Ok((mesh, sources))
}

/// Cuts one closed body out of another. Colours are dropped.
pub fn difference(body: &Mesh, cut: &Mesh) -> Result<Mesh, SolidError> {
    finish(&import(body)?.difference(&import(cut)?))
}

/// Removes triangles that aren't needed to stay within about `tolerance` mm of the surface. The result is closed.
/// Colours are dropped.
///
/// Walls thinner than the tolerance can vanish.
pub fn simplify(body: &Mesh, tolerance: f32) -> Result<Mesh, SolidError> {
    simplify_pieces(body, |_| 0, tolerance).map(|(mesh, _)| mesh)
}

/// The same for a body whose surface consists of several pieces, for example in other colours. `piece_of` names that of each
/// triangle. The borders between them stay where they are, to within the tolerance. Returns the piece of each triangle, too.
pub fn simplify_pieces(
    body: &Mesh,
    piece_of: impl Fn(usize) -> u8,
    tolerance: f32,
) -> Result<(Mesh, Vec<u8>), SolidError> {
    // The library never joins triangles with different ids.
    let ids: Vec<i32> = (0..=u8::MAX).map(|_| new_id()).collect();
    let mut shape = import_pieces(body, |triangle| ids[usize::from(piece_of(triangle))])?.into_impl();
    // The surface may move by the library's tolerance to either side of a plane, which adds up to twice as much.
    shape.tolerance = shape.tolerance.max(f64::from(tolerance) / 2.0);
    find_flat_faces(&mut shape);
    simplify_topology(&mut shape, 0);
    shape.sort_geometry();
    let (mut mesh, origins) = export(&Manifold::from_impl(shape))?;
    separate_twins(&mut mesh, STEP);
    let piece = |origin| ids.iter().position(|&id| id == origin).map_or(0, |piece| piece as u8);
    let pieces = origins.into_iter().flat_map(|(origin, count)| repeat_n(piece(origin), count)).collect();
    Ok((mesh, pieces))
}

/// The convex hull of some points: the shape a rubber skin around them would take. Its corners are points of the
/// input. Points in one plane have no hull and give [`SolidError::Empty`].
pub fn hull(points: &[Vec3]) -> Result<Mesh, SolidError> {
    if !points.iter().all(|p| p.is_finite()) {
        return Err(SolidError::NotClosed(NOT_FINITE.into()));
    }
    let (mesh, _) = export(&Manifold::hull(&points.iter().map(exact).collect::<Vec<_>>()))?;
    let flat = mesh.volume() <= mesh.area() * f64::from(resolution(points));
    if flat { Err(SolidError::Empty) } else { Ok(mesh) }
}

/// A point as the library stores it.
fn exact(point: &Vec3) -> linalg::Vec3 {
    let [x, y, z] = point.to_array().map(f64::from);
    linalg::Vec3::new(x, y, z)
}

/// Takes a result back and makes sure that it stays closed in a file.
fn finish(body: &Manifold) -> Result<Mesh, SolidError> {
    let (mut mesh, _) = export(body)?;
    separate_twins(&mut mesh, STEP);
    Ok(mesh)
}

/// Takes a result back. Also tells from which body its triangles come: the library's id of that body and how many triangles
/// follow one another, in the order of the mesh.
fn export(body: &Manifold) -> Result<(Mesh, Vec<(i32, usize)>), SolidError> {
    if body.status() != Error::NoError {
        return Err(SolidError::NotClosed(body.status().to_string()));
    }
    let raw = body.get_mesh_glp::<f32, u32>(-1);
    let mesh = Mesh::new(
        raw.vert_properties.as_chunks().0.iter().map(|p| Vec3::from_array(*p)).collect(),
        raw.tri_verts.as_chunks().0.to_vec(),
    );
    debug_assert!(mesh.surface().is_closed());
    let lengths = raw.run_index.windows(2).map(|ends| (ends[1] - ends[0]) as usize / 3);
    let runs = raw.run_original_id.iter().map(|&id| id as i32).zip(lengths);
    let origins = runs.filter(|&(_, count)| count > 0).collect();
    if mesh.is_empty() { Err(SolidError::Empty) } else { Ok((mesh, origins)) }
}
