use miniaturist_figure::Piece;
use miniaturist_geometry::{Mesh, solid};

use crate::fine::scale;

/// Print services for full colour take no more triangles for a small figure. That is the least of those that tell their limit.
pub const MOST_TRIANGLES: usize = 200_000;
/// How far the surface may move at once to get there, in mm, see [`scale`]. Nobody sees it on a print.
const TOLERANCE: f32 = 0.2;

/// The finished figure with as few triangles as a print service wants, and the piece of each of them. It is still one closed
/// body. If that isn't possible, it keeps more than [`MOST_TRIANGLES`].
pub fn for_service(mesh: &Mesh, pieces: &[Piece], height_mm: f32) -> (Mesh, Vec<Piece>) {
    /// After so many tries, the tolerance is right to within a few percent.
    const TRIES: usize = 7;
    let mut best = (mesh.clone(), pieces.to_vec());
    if mesh.triangles.len() <= MOST_TRIANGLES {
        return best;
    }
    let highest = TOLERANCE * scale(height_mm);
    let (mut low, mut high, mut tolerance) = (highest / 100.0, highest, highest);
    for _ in 0..=TRIES {
        let found = lighter(mesh, pieces, tolerance, height_mm);
        let count = found.as_ref().map(|(mesh, _)| mesh.triangles.len());
        let is_enough = count.is_some_and(|count| count <= MOST_TRIANGLES);
        if is_enough {
            high = tolerance;
        } else if tolerance < highest {
            low = tolerance;
        }
        if let Some(found) = found.filter(|it| is_enough || it.0.triangles.len() < best.0.triangles.len()) {
            best = found;
        }
        if tolerance == highest && count.is_some() && !is_enough {
            break;
        }
        tolerance = (low * high).sqrt();
    }
    best
}

/// The same with fewer triangles. None if it would fall to pieces.
fn lighter(mesh: &Mesh, pieces: &[Piece], tolerance: f32, height_mm: f32) -> Option<(Mesh, Vec<Piece>)> {
    const PIECES: [Piece; 3] = [Piece::Figure, Piece::Base, Piece::Name];
    let once = |mesh: &Mesh, pieces: &[Piece]| {
        let of = |triangle: usize| pieces[triangle] as u8;
        let (mesh, pieces) = solid::simplify_pieces(mesh, of, tolerance).ok()?;
        let (body, kept) = one_body(&mesh, height_mm)?;
        let pieces = pieces.into_iter().zip(kept).filter(|(_, is_kept)| *is_kept);
        Some((body, pieces.map(|(piece, _)| PIECES[usize::from(piece)]).collect::<Vec<_>>()))
    };
    let first = once(mesh, pieces)?;
    // Shaggy fur needs a second time. That does far more than a higher tolerance.
    let is_near = (MOST_TRIANGLES + 1..2 * MOST_TRIANGLES).contains(&first.0.triangles.len());
    let second = is_near.then(|| once(&first.0, &first.1)).flatten();
    Some(second.unwrap_or(first))
}

/// The mesh without what came off when the surface moved, and for each triangle whether it is still there: splinters, and hollow
/// spaces inside, which no printer needs. None if more than that came off, or if it isn't closed.
fn one_body(mesh: &Mesh, height_mm: f32) -> Option<(Mesh, Vec<bool>)> {
    /// In mm³, see [`scale`].
    const SPLINTER: f64 = 0.1;
    let (labels, count) = mesh.body_labels();
    let bodies = mesh.split(&labels, count);
    // That of a hollow space is negative.
    let volumes: Vec<f64> = bodies.iter().map(Mesh::volume).collect();
    let largest = (0..count).max_by(|&a, &b| volumes[a].total_cmp(&volumes[b]))?;
    let splinter = SPLINTER * f64::from(scale(height_mm)).powi(3);
    let is_whole = (0..count).all(|body| body == largest || volumes[body] < splinter);
    let body = bodies.into_iter().nth(largest).filter(|body| is_whole && body.surface().is_closed())?;
    Some((body, labels.into_iter().map(|label| label as usize == largest).collect()))
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::glam::Vec3;

    use super::*;
    use crate::{
        fine::refine,
        shapes::{Painted, block, on_base},
    };

    #[test]
    fn a_hollow_space_goes_and_a_loose_part_does_not() {
        let cube = |from: f32, to: f32| block(Vec3::splat(from), Vec3::splat(to));
        let with = |other: &Mesh| {
            let mut both = cube(0.0, 20.0);
            both.append(other);
            both
        };
        // A tunnel through the fur pinches off at both ends. What is left of it is far larger than a splinter.
        let mut hollow = cube(5.0, 8.0);
        hollow.triangles.iter_mut().for_each(|triangle| triangle.swap(1, 2));
        let (body, kept) = one_body(&with(&hollow), 60.0).unwrap();
        assert!((body.volume() - 8000.0).abs() < 0.01, "{}", body.volume());
        assert_eq!(kept, [vec![true; 12], vec![false; 12]].concat());
        // An ear has to stay where it is, but nobody misses a splinter.
        assert!(one_body(&with(&cube(25.0, 26.0)), 60.0).is_none());
        assert!(one_body(&with(&cube(25.0, 25.3)), 60.0).is_some());
    }

    #[test]
    fn a_small_figure_stays_as_it_is() {
        let painted = on_base("Mo", |_, _| 0);
        let (mesh, pieces) = for_service(&painted.mesh, &painted.pieces, 60.0);
        assert!(mesh == painted.mesh && pieces == painted.pieces);
    }

    /// A figure on a base with fur that is so rough, relative to its size. Without it, nearly all triangles would be
    /// superfluous.
    fn furry(longest: f32, rough: f32) -> (Mesh, Vec<Piece>) {
        let Painted { mut mesh, mut pieces, .. } = on_base("Mo", |_, _| 0);
        refine(&mut mesh, &mut pieces, |piece| piece == Piece::Figure, longest);
        for (i, at) in mesh.positions.iter_mut().enumerate().filter(|(_, at)| at.z > 15.0) {
            *at *= 1.0 + rough * ((i * 7919) % 13) as f32 / 13.0;
        }
        (mesh, pieces)
    }

    #[test]
    fn shaggy_fur_gets_as_few_triangles_as_smooth_fur() {
        let (mesh, pieces) = furry(1.2, 0.003);
        let once = solid::simplify_pieces(&mesh, |i| pieces[i] as u8, TOLERANCE).unwrap().0;
        assert!(once.triangles.len() > MOST_TRIANGLES, "{}", once.triangles.len());
        let (light, of) = for_service(&mesh, &pieces, 60.0);
        assert!(light.triangles.len() <= MOST_TRIANGLES, "{}", light.triangles.len());
        assert_eq!(of.len(), light.triangles.len());
        assert!(light.surface().is_closed() && light.body_labels().1 == 1);
        assert!((light.volume() / mesh.volume() - 1.0).abs() < 0.005);
    }

    #[test]
    fn a_large_one_gets_fewer_triangles_and_keeps_its_pieces() {
        let (mesh, pieces) = furry(1.5, 0.002);
        assert!(mesh.triangles.len() > MOST_TRIANGLES, "{}", mesh.triangles.len());
        let (light, of) = for_service(&mesh, &pieces, 60.0);
        assert!(light.triangles.len() <= MOST_TRIANGLES, "{}", light.triangles.len());
        assert_eq!(of.len(), light.triangles.len());
        assert!(light.surface().is_closed() && light.body_labels().1 == 1);
        assert!((light.volume() / mesh.volume() - 1.0).abs() < 0.005);
        let area = |mesh: &Mesh, pieces: &[Piece], wanted| {
            let own = mesh.triangles.iter().zip(pieces).filter(|(_, piece)| **piece == wanted);
            Mesh::new(mesh.positions.clone(), own.map(|(&triangle, _)| triangle).collect()).area()
        };
        for piece in [Piece::Base, Piece::Name] {
            let [before, after] = [area(&mesh, &pieces, piece), area(&light, &of, piece)];
            assert!((after / before - 1.0).abs() < 0.05, "{piece:?}: {before} {after}");
        }
    }
}
