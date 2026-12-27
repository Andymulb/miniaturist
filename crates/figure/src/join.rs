//! Joins the figure with its base into the one closed body that a printer needs.

use std::f64::consts::TAU;

use miniaturist_geometry::{
    Mesh,
    glam::DVec3,
    solid::{SolidError, simplify, union_with_sources},
};
use rayon::{ThreadPoolBuilder, prelude::*};
use serde::{Deserialize, Serialize};

use crate::{FigureError, base::Pedestal};

/// How far the surface may move to save triangles, in mm. No printer shows it.
const TOLERANCE: f32 = 0.01;

/// Volume in mm³ below which a separate body is a crumb.
const CRUMB: f64 = 1.0;

/// What a bit of the finished surface belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Piece {
    /// The figure itself, with its feet.
    Figure,
    /// The base without the letters on it.
    Base,
    /// The letters on the base.
    Name,
}

/// Takes out triangles that no print shows, and with them most of the size of the file. Returns the figure without its
/// hidden cavities, and what came off because it only hung by a thread.
pub(crate) fn lighten(figure: &Mesh) -> Result<(Mesh, Vec<Mesh>), FigureError> {
    /// Three times what a shaggy dog needs. Each million takes half a gigabyte of memory.
    const MOST_TRIANGLES: usize = 5_000_000;
    if figure.triangles.len() > MOST_TRIANGLES {
        return Err(FigureError::Model("it is as full of holes as a sponge".into()));
    }
    let (figure, mut rest) = take_apart(&solid(|| simplify(figure, TOLERANCE))?)?;
    rest.retain(|body| body.volume() > 0.0);
    Ok((figure, rest))
}

/// Joins figure, base and letters into one closed body that stays closed when written to a file. Also tells to what each
/// of its triangles belongs.
pub(crate) fn join(figure: &Mesh, pedestal: &Pedestal) -> Result<(Mesh, Vec<Piece>), FigureError> {
    let (base, letters) = (pedestal.base.iter(), pedestal.letters.iter());
    let named = base.map(|body| (Piece::Base, body)).chain(letters.map(|body| (Piece::Name, body)));
    let (names, bodies): (Vec<_>, Vec<_>) = [(Piece::Figure, figure)].into_iter().chain(named).unzip();
    let (joined, sources) = solid(|| union_with_sources(&bodies))?;
    let (labels, count) = joined.body_labels();
    let (largest, joined, rest) = largest_of(joined.split(&labels, count))?;
    let pieces = labels.iter().zip(sources).filter(|(label, _)| **label as usize == largest);
    let pieces = pieces.map(|(_, source)| names[source]).collect();
    // A space inside has a negative volume, but not if its walls went through each other when the feet got stronger.
    let is_loose = |body: &&Mesh| body.volume() >= CRUMB && !is_inside(&joined, body.positions[0].as_dvec3());
    let loose = rest.iter().filter(is_loose).count();
    if loose > 0 {
        return Err(FigureError::Model(format!("it falls into {} pieces on its base", loose + 1)));
    }
    if !is_closed_in_a_file(&joined) {
        return Err(FigureError::Model("its surface has gaps after it was joined with the base".into()));
    }
    Ok((joined, pieces))
}

/// Does exact work on bodies.
///
/// It goes in so many small steps that many threads only keep each other busy: a few are as fast and take a third of the
/// processor time.
fn solid<T: Send>(work: impl FnOnce() -> Result<T, SolidError> + Send) -> Result<T, FigureError> {
    const THREADS: usize = 3;
    let result = match ThreadPoolBuilder::new().num_threads(THREADS).build() {
        Ok(pool) => pool.install(work),
        Err(_) => work(),
    };
    result.map_err(|error| FigureError::Model(error.to_string()))
}

/// Splits a mesh into its largest body and the others. Closed spaces inside it, for example between belly and base, are
/// others, too. So they are filled.
fn take_apart(mesh: &Mesh) -> Result<(Mesh, Vec<Mesh>), FigureError> {
    largest_of(mesh.bodies()).map(|(_, largest, others)| (largest, others))
}

/// Takes the largest body out of several and tells where it was.
fn largest_of(mut bodies: Vec<Mesh>) -> Result<(usize, Mesh, Vec<Mesh>), FigureError> {
    let largest = (0..bodies.len()).max_by(|&a, &b| bodies[a].volume().total_cmp(&bodies[b].volume()));
    let largest = largest.filter(|&body| bodies[body].volume() > 0.0);
    let largest = largest.ok_or_else(|| FigureError::Model("nothing is left of it".into()))?;
    Ok((largest, bodies.swap_remove(largest), bodies))
}

/// Whether a place lies inside of a closed body: from there, its surface fills the view all around.
fn is_inside(body: &Mesh, place: DVec3) -> bool {
    let view = |&triangle: &[u32; 3]| {
        let [a, b, c] = body.corners(triangle).map(|corner| (corner.as_dvec3() - place).normalize_or_zero());
        2.0 * a.dot(b.cross(c)).atan2(1.0 + a.dot(b) + b.dot(c) + c.dot(a))
    };
    body.triangles.par_iter().map(view).sum::<f64>() > TAU
}

/// Whether a mesh is still closed for somebody who reads it from a file, where points at the same place are one point.
fn is_closed_in_a_file(mesh: &Mesh) -> bool {
    let mut read = mesh.clone();
    read.weld();
    read.surface().is_closed()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use miniaturist_geometry::{
        files::{Format, read, write_3mf, write_stl},
        glam::{Affine3A, Vec2, Vec3, vec3},
        solid::union,
    };

    use super::*;
    use crate::{
        Base, Font, Method,
        base::layout,
        shapes::{ball, block, rod},
    };

    /// Puts a figure on a base with a name.
    fn on_base(figure: &Mesh) -> Result<(Mesh, Vec<Piece>), FigureError> {
        let base = Base { name: "Mo".into(), font: Font::Sans, ..Base::default() };
        let layout = layout(figure, &base, &Method::default().limits())?;
        let mut figure = figure.clone();
        figure.transform(Affine3A::from_translation(layout.shift));
        join(&figure, &layout.build())
    }

    #[test]
    fn stays_one_closed_body_in_a_file() {
        let figure = union(&[&ball(vec3(0.0, 0.0, 30.0), 12.0), &rod(Vec2::ZERO, [0.0, 25.0], 4.0)]).unwrap();
        let (mut figure, _) = lighten(&figure).unwrap();
        figure.append(&ball(vec3(20.0, 0.0, 30.0), 0.5));
        let (joined, _) = on_base(&figure).unwrap();
        let (mut stl, mut threemf) = (Vec::new(), Cursor::new(Vec::new()));
        write_stl(&joined, &mut stl).unwrap();
        write_3mf(&joined, None, "Mo", "", &mut threemf).unwrap();
        for (file, format) in [(stl, Format::Stl), (threemf.into_inner(), Format::ThreeMf)] {
            let read = read(&file, format).unwrap();
            assert!(read.surface().is_closed(), "{format:?}: {:?}", read.surface());
            assert_eq!(read.body_labels().1, 1, "{format:?}");
            assert!((read.volume() - joined.volume()).abs() < 1e-3 * joined.volume(), "{format:?}");
        }
    }

    #[test]
    fn knows_what_belongs_to_figure_base_and_name() {
        let post = rod(Vec2::ZERO, [0.0, 25.0], 4.0);
        let figure = union(&[&ball(vec3(0.0, 0.0, 30.0), 12.0), &post]).unwrap();
        let (joined, pieces) = on_base(&figure).unwrap();
        assert_eq!(pieces.len(), joined.triangles.len());
        let top = Base::default().height_mm;
        for (&triangle, piece) in joined.triangles.iter().zip(&pieces) {
            let [a, b, c] = joined.corners(triangle);
            let middle = (a + b + c) / 3.0;
            // The letters stand on the base, away from the foot, and are lower than the ball.
            let expected = match middle.z {
                z if z < top + 1e-3 => Piece::Base,
                _ if middle.truncate().length() < 4.0 || middle.z > 10.0 => Piece::Figure,
                _ => Piece::Name,
            };
            assert_eq!(*piece, expected, "{middle}");
        }
        assert!([Piece::Figure, Piece::Base, Piece::Name].iter().all(|piece| pieces.contains(piece)));
    }

    #[test]
    fn refuses_a_sponge_before_it_takes_all_memory() {
        let error = lighten(&Mesh::new(vec![Vec3::ZERO; 3], vec![[0, 1, 2]; 5_000_001])).unwrap_err();
        assert!(error.to_string().contains("sponge"), "{error}");
    }

    #[test]
    fn keeps_the_largest_body_and_fills_its_cavities() {
        let [body, ear] = [ball(vec3(0.0, 0.0, 10.0), 10.0), ball(vec3(20.0, 0.0, 10.0), 3.0)];
        let mut cavity = ball(vec3(0.0, 0.0, 12.0), 5.0);
        cavity.invert();
        let mut figure = ear.clone();
        figure.append(&body);
        figure.append(&cavity);
        let (light, rest) = lighten(&figure).unwrap();
        assert!((light.volume() - body.volume()).abs() < 0.005 * body.volume());
        assert_eq!((light.body_labels().1, rest.len()), (1, 1));
        assert!((rest[0].volume() - ear.volume()).abs() < 0.02 * ear.volume());
    }

    #[test]
    fn saves_triangles_but_moves_nothing_far() {
        let mut figure = ball(Vec3::ZERO, 10.0);
        // Four times as many triangles for the same shape.
        for _ in 0..2 {
            figure = in_four(&figure);
        }
        let (light, _) = lighten(&figure).unwrap();
        assert!(light.triangles.len() * 8 < figure.triangles.len());
        assert!((light.volume() - figure.volume()).abs() < f64::from(TOLERANCE) * figure.area());
    }

    /// Splits every triangle in four without changing the shape.
    fn in_four(mesh: &Mesh) -> Mesh {
        let corners = mesh.triangles.iter().flat_map(|&triangle| {
            let [a, b, c] = mesh.corners(triangle);
            let [ab, bc, ca] = [a.midpoint(b), b.midpoint(c), c.midpoint(a)];
            [a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]
        });
        let corners: Vec<Vec3> = corners.collect();
        let triangles = (0..corners.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        let mut split = Mesh::new(corners, triangles);
        split.weld();
        split
    }

    #[test]
    fn says_when_something_does_not_hang_together() {
        let mut figure = ball(vec3(0.0, 0.0, 10.0), 10.0);
        figure.append(&ball(vec3(30.0, 0.0, 30.0), 5.0));
        let error = on_base(&figure).unwrap_err().to_string();
        assert!(error.contains("falls into 2 pieces"), "{error}");
        assert!(lighten(&figure.with_triangles(figure.triangles[1..].to_vec())).is_err());
    }

    #[test]
    fn bodies_that_touch_in_an_edge_are_not_closed_in_a_file() {
        let mut blocks = block(Vec3::ZERO, Vec3::ONE);
        blocks.append(&block(vec3(-1.0, -1.0, 0.0), Vec3::Z));
        assert!(blocks.surface().is_closed() && !is_closed_in_a_file(&blocks));
    }
}
