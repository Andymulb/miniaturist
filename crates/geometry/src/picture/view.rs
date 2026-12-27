use glam::{IVec2, Vec2, Vec3, vec3};
use image::RgbImage;
use rayon::prelude::*;

use super::{
    Camera, PictureSize,
    spots::{Spot, spots},
};
use crate::{
    Mesh,
    srgb::{from_srgb, to_srgb},
};

/// How a view is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint<'a> {
    /// Light grey clay, which shows the form best.
    Clay,
    /// The colours of the mesh.
    Colors,
    /// A printed figure with a colour in sRGB for each point of the mesh.
    Points(&'a [[u8; 3]]),
    /// A printed figure with a colour for each triangle.
    Triangles {
        /// The colours in sRGB.
        colors: &'a [[u8; 3]],
        /// The place in `colors` for each triangle of the mesh.
        triangles: &'a [u8],
    },
}

/// sRGB colour behind the figure.
pub(super) const BACKGROUND: [u8; 3] = [240; 3];
/// sRGB colour of the clay.
const CLAY: [u8; 3] = [190, 187, 180];

/// Direction towards a light in the camera's frame, and its strength. The main light stands at the upper left, far
/// enough to the side to bring out relief. The weak one opposite shows what lies in the main light's shadow.
const LIGHTS: [(Vec3, f32); 2] = [(vec3(-0.628, 0.523, 0.576), 1.0), (vec3(0.62, -0.25, 0.744), 0.17)];
/// How much light black plastic throws back, seen from where the lamp shines on it. Without that, nobody would see the form
/// of a black figure.
const SHEEN: f32 = 0.03;
/// Light from everywhere.
const AMBIENT: f32 = 0.05;

/// Views are drawn this many times larger in both directions and then shrunk, which smooths the edges.
const LARGER: u32 = 2;
/// Pixels of the large drawing that become one in the end.
const PARTS: u32 = LARGER * LARGER;

/// A lit view on a light background, smoothed at the edges.
pub fn view(mesh: &Mesh, camera: &Camera, size: PictureSize, paint: Paint) -> RgbImage {
    let larger = LARGER as f32;
    let camera = Camera { focal: camera.focal * larger, center: camera.center * larger, ..*camera };
    let drawn_size = PictureSize { width: size.width * LARGER, height: size.height * LARGER };
    let scene = Scene {
        size: drawn_size,
        focal: camera.focal,
        spots: spots(mesh, &camera, drawn_size, paint),
        steps: steps(drawn_size),
        sheen: if matches!(paint, Paint::Points(_) | Paint::Triangles { .. }) { SHEEN } else { 0.0 },
    };
    let mut picture = RgbImage::new(size.width, size.height);
    picture.par_chunks_mut(3 * size.width.max(1) as usize).enumerate().for_each(|(y, row)| {
        for (x, pixel) in row.as_chunks_mut().0.iter_mut().enumerate() {
            let corner = IVec2::new(x as i32, y as i32) * LARGER as i32;
            let light: Vec3 = (0..PARTS).map(|part| scene.light(corner, part)).sum();
            *pixel = to_srgb(light / PARTS as f32);
        }
    });
    picture
}

/// The large drawing.
struct Scene {
    size: PictureSize,
    /// Distance of the picture plane, in pixels.
    focal: f32,
    /// What each pixel shows, row by row.
    spots: Vec<Option<Spot>>,
    /// From a pixel to its surroundings.
    steps: Vec<IVec2>,
    /// How much the surface shines: a print does, a photo doesn't.
    sheen: f32,
}

impl Scene {
    /// What a pixel shows; `None` outside of the picture too.
    fn spot(&self, pixel: IVec2) -> Option<&Spot> {
        // Negative numbers become very large.
        let (x, y) = (pixel.x as u32, pixel.y as u32);
        if x >= self.size.width || y >= self.size.height {
            return None;
        }
        self.spots[y as usize * self.size.width as usize + x as usize].as_ref()
    }

    /// Light that comes from one of the pixels that become one in the end.
    fn light(&self, corner: IVec2, part: u32) -> Vec3 {
        let pixel = corner + IVec2::new((part % LARGER) as i32, (part / LARGER) as i32);
        let Some(spot) = self.spot(pixel) else { return from_srgb(BACKGROUND) };
        let light: f32 =
            LIGHTS.iter().map(|(from, strength)| strength * spot.normal.dot(*from).max(0.0)).sum();
        let light = (AMBIENT + light) * self.crease(pixel, part, spot);
        // Full light and shadow show the form best. But colours have to stay clear in the shadow, dark fur above all.
        spot.color.map_or(from_srgb(CLAY) * light, |color| {
            from_srgb(color) * (0.5 + 0.5 * light) + self.sheen * light * light
        })
    }

    /// Makes creases darker and ridges a little brighter: 1 on a plain, less where the surroundings rise.
    fn crease(&self, pixel: IVec2, part: u32, spot: &Spot) -> f32 {
        let pixel_width = -spot.place.z / self.focal;
        // Pixels that become one in the end take different steps, so that together they see more.
        let steps = self.steps.iter().skip(part as usize).step_by(PARTS as usize);
        let count = 2 * steps.len();
        let mut rise = 0.0;
        // Opposite steps cancel out how the surface is tilted.
        for step in steps.flat_map(|&step| [step, -step]) {
            let Some(other) = self.spot(pixel + step) else { continue };
            let way = other.place - spot.place;
            // Things far in front of or behind the place don't belong to its surroundings.
            let far = way.length_squared() / (step.length_squared() as f32 * (3.0 * pixel_width).powi(2));
            if far < 1.0 {
                rise += way.normalize_or_zero().dot(spot.normal) * (1.0 - far);
            }
        }
        rise /= count as f32;
        if rise > 0.0 { (-4.0 * rise).exp() } else { 1.0 - 1.5 * rise }
    }
}

/// Steps from a pixel to its surroundings: as many short ones, which find fine relief, as long ones, which find folds.
fn steps(size: PictureSize) -> Vec<IVec2> {
    const COUNT: u32 = 128;
    let shortest = LARGER as f32;
    let longest = (0.03 * size.width.min(size.height) as f32).max(shortest);
    let step = |i: u32| {
        let length = shortest * (longest / shortest).powf(i as f32 / (COUNT - 1) as f32);
        // The golden angle spreads the directions evenly.
        (Vec2::from_angle(i as f32 * 2.399_963) * length).round().as_ivec2()
    };
    (0..COUNT).map(step).collect()
}

#[cfg(test)]
mod tests {
    use glam::{Affine3A, Mat3A, vec3a};
    use image::imageops;

    use super::*;

    const SIZE: PictureSize = PictureSize { width: 200, height: 200 };
    /// Looks straight down. 80 pixels show one unit.
    const CAMERA: Camera = Camera {
        from_world: Affine3A { matrix3: Mat3A::IDENTITY, translation: vec3a(0.0, 0.0, -10.0) },
        focal: 800.0,
        center: Vec2::splat(100.5),
    };

    /// A sheet from (-1, -1) to (1, 1) that rises to `height(x, y)`, made of `cells` x `cells` squares.
    fn relief_of(cells: u32, height: impl Fn(f32, f32) -> f32) -> Mesh {
        let side = cells + 1;
        let place = |i: u32| {
            let [x, y] = [i % side, i / side].map(|i| 2.0 * i as f32 / cells as f32 - 1.0);
            vec3(x, y, height(x, y))
        };
        let squares = (0..side * cells).filter(|i| i % side < cells);
        let triangles = squares.flat_map(|i| [[i, i + 1, i + 1 + side], [i, i + 1 + side, i + side]]);
        Mesh::new((0..side * side).map(place).collect(), triangles.collect())
    }

    fn relief(height: impl Fn(f32, f32) -> f32) -> Mesh {
        relief_of(40, height)
    }

    fn clay(mesh: &Mesh) -> RgbImage {
        view(mesh, &CAMERA, SIZE, Paint::Clay)
    }

    /// The colour with which a place appears.
    fn color(picture: &RgbImage, place: Vec3) -> [i32; 3] {
        let (at, _) = CAMERA.project(place).unwrap();
        picture.get_pixel(at.x as u32, at.y as u32).0.map(i32::from)
    }

    #[test]
    fn light_comes_from_the_upper_left() {
        let picture = clay(&relief(|x, y| -(x * x + y * y) / 2.0));
        let [lit, dark] = [vec3(-0.6, 0.6, -0.36), vec3(0.6, -0.6, -0.36)].map(|p| color(&picture, p)[0]);
        assert!(lit > dark + 50, "{lit} {dark}");
        assert_eq!(picture.get_pixel(0, 0).0, BACKGROUND);
    }

    #[test]
    fn edges_are_soft() {
        let picture = clay(&relief(|_, _| 0.0));
        // The sheet begins in the middle of column 20.
        let [outside, edge, inside] = [19, 20, 21].map(|x| picture.get_pixel(x, 100).0[0]);
        assert_eq!(outside, BACKGROUND[0]);
        assert!(inside + 15 < edge && edge + 15 < outside, "{inside} {edge} {outside}");
    }

    #[test]
    fn creases_are_darker_and_ridges_brighter() {
        for side in [-1.0, 1.0] {
            // Two places on the same slope, so without the fold they'd look the same.
            let look = |slope: f32| {
                let picture = clay(&relief(|x, _| slope * x.abs()));
                [0.01, 0.5].map(|x| color(&picture, vec3(side * x, 0.0, slope * x))[0])
            };
            let ([crease, slope], [ridge, other_slope]) = (look(1.0), look(-1.0));
            assert!(5 * crease < 4 * slope, "{crease} {slope}");
            assert!(20 * ridge > 21 * other_slope, "{ridge} {other_slope}");
        }
    }

    #[test]
    fn things_far_in_front_do_not_change_the_shade() {
        // A sheet and, halfway to the camera, another one over its right half.
        let mut mesh = relief(|_, _| 0.0);
        let mut near = mesh.clone();
        near.transform(Affine3A::from_translation(vec3(1.0, 0.0, 5.0)));
        mesh.append(&near);
        let picture = clay(&mesh);
        for place in [vec3(-0.03, 0.0, 0.0), vec3(0.03, 0.0, 5.0)] {
            let far_from_the_edge = place + place.x.signum() * 0.4 * Vec3::X;
            assert_eq!(color(&picture, place), color(&picture, far_from_the_edge));
        }
    }

    /// The largest difference between two pictures of the same size.
    fn difference(a: &RgbImage, b: &RgbImage) -> u8 {
        a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
    }

    #[test]
    fn a_coarse_bowl_looks_like_a_fine_one() {
        let bowl = |cells| clay(&relief_of(cells, |x, y| (x * x + y * y) / 2.0));
        // The outlines differ, so only the inner part counts.
        let [coarse, fine] = [10, 100].map(|n| imageops::crop_imm(&bowl(n), 40, 40, 120, 120).to_image());
        assert!(difference(&coarse, &fine) <= 4);
    }

    #[test]
    fn both_sides_of_an_open_surface_look_the_same() {
        let mut mesh = relief(|x, y| (4.0 * x).sin() * (3.0 * y).cos() / 5.0);
        let picture = clay(&mesh);
        for triangle in mesh.triangles.iter_mut().step_by(3) {
            triangle.swap(1, 2);
        }
        assert!(difference(&clay(&mesh), &picture) <= 8);
    }

    #[test]
    fn colors_stay_clear_in_the_shadow() {
        let mut hill = relief(|x, y| -(x * x + y * y));
        hill.colors = vec![[220, 30, 30]; hill.positions.len()];
        let picture = view(&hill, &CAMERA, SIZE, Paint::Colors);
        let [red, green, blue] = color(&picture, vec3(0.6, -0.6, -0.72));
        assert!(red > 150 && green < 40 && blue < 40, "{red} {green} {blue}");
    }

    #[test]
    fn shows_the_colors_of_the_mesh() {
        let mut mesh = relief(|_, _| 0.0);
        let plain = clay(&mesh);
        assert!(view(&mesh, &CAMERA, SIZE, Paint::Colors) == plain);
        mesh.colors =
            mesh.positions.iter().map(|p| if p.x < 0.0 { [30, 60, 200] } else { [200, 60, 30] }).collect();
        assert!(clay(&mesh) == plain);
        let picture = view(&mesh, &CAMERA, SIZE, Paint::Colors);
        let [[r, _, b], [r2, _, b2]] = [-0.5, 0.5].map(|x| color(&picture, vec3(x, 0.0, 0.0)));
        assert!(b > 3 * r && r2 > 3 * b2);
    }

    #[test]
    fn shows_a_color_for_each_triangle() {
        let mut mesh = relief(|_, _| 0.0);
        let is_right = |&triangle: &[u32; 3]| mesh.corners(triangle).iter().all(|corner| corner.x > -1e-3);
        let triangles: Vec<_> = mesh.triangles.iter().map(|triangle| u8::from(is_right(triangle))).collect();
        let colors = [[30, 60, 200], [200, 60, 30]];
        let picture = view(&mesh, &CAMERA, SIZE, Paint::Triangles { colors: &colors, triangles: &triangles });
        // The colours change within a pixel, as nothing runs into something else.
        let [[r, _, b], [r2, _, b2]] = [-0.02, 0.02].map(|x| color(&picture, vec3(x, 0.0, 0.0)));
        assert!(b > 3 * r && r2 > 3 * b2);
        mesh.colors = vec![colors[0]; mesh.positions.len()];
        let one = Paint::Triangles { colors: &colors, triangles: &vec![0; triangles.len()] };
        let [printed, photo] =
            [one, Paint::Colors].map(|paint| color(&view(&mesh, &CAMERA, SIZE, paint), Vec3::ZERO));
        assert!((0..3).all(|i| (0..20).contains(&(printed[i] - photo[i]))), "{printed:?} {photo:?}");
    }

    #[test]
    fn black_plastic_shows_its_form() {
        let ridge = relief(|x, _| 0.5 - 0.5 * x.abs());
        let black = Paint::Triangles { colors: &[[0x26; 3]], triangles: &vec![0; ridge.triangles.len()] };
        let picture = view(&ridge, &CAMERA, SIZE, black);
        let [[left, ..], [right, ..]] = [-0.5, 0.5].map(|x| color(&picture, vec3(x, 0.0, 0.25)));
        assert!(left > right + 10, "{left} {right}");
    }

    #[test]
    fn threads_do_not_change_the_view() {
        let mesh = relief(|x, y| (9.0 * x).sin() * (7.0 * y).cos() / 5.0);
        let [one, many] = [1, 5].map(|threads| {
            rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| clay(&mesh))
        });
        assert!(one == many);
    }
}
