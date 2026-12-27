use std::ops::Range;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

use image::GrayImage;
use rayon::prelude::*;

use super::{
    Camera, PictureSize,
    fill::{fill, nearness_along},
};
use crate::Mesh;

/// What each pixel of a drawn mesh shows.
pub struct Drawing {
    /// Size of the picture.
    pub size: PictureSize,
    /// Distance along the line of sight per pixel, row by row; infinite where there is no mesh.
    pub depth: Vec<f32>,
    /// Number of the triangle per pixel; `u32::MAX` where there is no mesh.
    pub triangle: Vec<u32>,
}

/// Draws a mesh. Pixels belong to a triangle when their middle lies inside it.
pub fn draw(mesh: &Mesh, camera: &Camera, size: PictureSize) -> Drawing {
    // A pixel is one number: the nearness of its triangle, then the number of the triangle, inverted. The largest
    // one stays. So the order in which the threads come by doesn't matter, and of two triangles at the same
    // distance the first one wins. Zero means that nothing is there.
    let pixels: Vec<AtomicU64> = (0..size.area()).map(|_| AtomicU64::new(0)).collect();
    fill(mesh, camera, size, |triangle, corners, row, columns| {
        let (first, step) = nearness_along(corners, row, columns.start);
        for (i, pixel) in pixels_of(&pixels, size, row, columns).iter().enumerate() {
            let nearness = (first + step * i as f64) as f32;
            let value = u64::from(nearness.to_bits()) << 32 | u64::from(!triangle);
            if value > pixel.load(Relaxed) {
                pixel.fetch_max(value, Relaxed);
            }
        }
    });
    let (mut depth, mut triangle) = (Vec::new(), Vec::new());
    pixels
        .into_par_iter()
        .map(AtomicU64::into_inner)
        .map(|value| (1.0 / f32::from_bits((value >> 32) as u32), !(value as u32)))
        .unzip_into_vecs(&mut depth, &mut triangle);
    Drawing { size, depth, triangle }
}

/// White where the mesh is, black elsewhere.
pub fn outline(mesh: &Mesh, camera: &Camera, size: PictureSize) -> GrayImage {
    let pixels: Vec<AtomicU8> = (0..size.area()).map(|_| AtomicU8::new(0)).collect();
    fill(mesh, camera, size, |_, _, row, columns| {
        for pixel in pixels_of(&pixels, size, row, columns) {
            pixel.store(255, Relaxed);
        }
    });
    let pixels = pixels.into_iter().map(AtomicU8::into_inner).collect();
    GrayImage::from_raw(size.width, size.height, pixels).expect("there is one byte per pixel")
}

fn pixels_of<T>(pixels: &[T], size: PictureSize, row: usize, columns: Range<usize>) -> &[T] {
    let start = row * size.width as usize;
    &pixels[start + columns.start..start + columns.end]
}

#[cfg(test)]
mod tests {
    use glam::{Affine3A, Vec2, Vec3, vec2, vec3};
    use proptest::prelude::*;

    use super::*;
    use crate::Bounds;

    const SIZE: PictureSize = PictureSize { width: 40, height: 30 };
    const CAMERA: Camera = Camera { from_world: Affine3A::IDENTITY, focal: 1.0, center: Vec2::ZERO };

    /// The place that `CAMERA` sees at (x, y) in the picture, `depth` away.
    fn at(x: f32, y: f32, depth: f32) -> Vec3 {
        vec3(x, -y, -1.0) * depth
    }

    /// Triangles that share no corners.
    fn loose(triangles: &[[Vec3; 3]]) -> Mesh {
        let numbers = (0..triangles.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
        Mesh::new(triangles.concat(), numbers.collect())
    }

    /// Distance from a place to the nearest edge of a triangle, positive inside.
    fn depth_inside([a, b, c]: [Vec2; 3], place: Vec2) -> f32 {
        let side = (b - a).perp_dot(c - a).signum();
        let beyond = |p: Vec2, q: Vec2| side * (q - p).normalize_or_zero().perp_dot(place - p);
        beyond(a, b).min(beyond(b, c)).min(beyond(c, a))
    }

    proptest! {
        #[test]
        fn agrees_with_project_to_a_hundredth_of_a_pixel(
            corners in prop::array::uniform3(prop::array::uniform3(-1.0f32..1.0)),
            turn in 0.0f32..360.0,
            tilt in -90.0f32..90.0,
        ) {
            let corners = corners.map(Vec3::from);
            let camera = Camera::around(Bounds { min: Vec3::NEG_ONE, max: Vec3::ONE }, turn, tilt, SIZE);
            let drawing = draw(&loose(&[corners]), &camera, SIZE);
            let projected = corners.map(|p| camera.project(p).unwrap().0);
            let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
            for (i, &depth) in drawing.depth.iter().enumerate() {
                let middle = vec2((i % 40) as f32, (i / 40) as f32) + 0.5;
                let inside = depth_inside(projected, middle);
                prop_assert!(inside.abs() < 0.01 || depth.is_finite() == (inside > 0.0), "{} at {}", inside, middle);
                if depth.is_finite() {
                    let sight = (middle - camera.center) / camera.focal;
                    let place = camera.from_world.inverse().transform_point3(at(sight.x, sight.y, depth));
                    prop_assert!((place - corners[0]).dot(normal).abs() < 1e-3);
                }
            }
        }
    }

    #[test]
    fn shows_the_nearest_triangle_and_the_first_of_equals() {
        let wall = |depth: f32| [at(-50.0, -50.0, depth), at(200.0, -50.0, depth), at(-50.0, 200.0, depth)];
        let [a, b, c] = wall(2.0);
        let drawing = draw(&loose(&[wall(3.0), [a, c, b], [a, b, c]]), &CAMERA, SIZE);
        assert!(drawing.triangle.iter().all(|&t| t == 1));
        assert!(drawing.depth.iter().all(|d| (d - 2.0).abs() < 1e-6));
    }

    #[test]
    fn draws_surfaces_that_reach_behind_the_camera() {
        // A wide floor just below the camera.
        const BELOW: f32 = 0.01;
        let [a, b] = [vec3(-100.0, -BELOW, 100.0), vec3(100.0, -BELOW, 100.0)];
        let [c, d] = [vec3(100.0, -BELOW, -100.0), vec3(-100.0, -BELOW, -100.0)];
        let camera = Camera { focal: 20.0, center: vec2(20.0, 15.0), ..CAMERA };
        let drawing = draw(&loose(&[[a, b, c], [a, c, d]]), &camera, SIZE);
        for (i, depth) in drawing.depth.into_iter().enumerate() {
            let below_horizon = (i / 40) as f32 + 0.5 - 15.0;
            if below_horizon < 0.0 {
                assert_eq!(depth, f32::INFINITY);
            } else {
                assert!((20.0 * BELOW / depth - below_horizon).abs() < 0.01, "{depth} in row {}", i / 40);
            }
        }
    }

    #[test]
    fn threads_do_not_change_the_picture() {
        // Many triangles lie at exactly the same place.
        let corner =
            |i: u32| at((i * 31 % 97) as f32 / 2.0, (i * 57 % 89) as f32 / 2.5, 1.0 + (i * 13 % 7) as f32);
        let triangles: Vec<_> = (0..20_000).map(|i| [corner(i), corner(i + 1), corner(i + 5)]).collect();
        let mesh = loose(&triangles);
        let drawn = [1, 2, 7].map(|threads| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            pool.install(|| (draw(&mesh, &CAMERA, SIZE), outline(&mesh, &CAMERA, SIZE)))
        });
        for (drawing, outline) in &drawn {
            assert_eq!(drawing.triangle, drawn[0].0.triangle);
            assert_eq!(drawing.depth, drawn[0].0.depth);
            assert!(
                outline.iter().zip(&drawing.triangle).all(|(&white, &t)| (white == 255) == (t != u32::MAX))
            );
        }
    }

    #[test]
    fn survives_impossible_numbers() {
        let numbers = [f32::NAN, f32::INFINITY, f32::MAX, -f32::MAX, f32::MIN_POSITIVE, 0.0, -1.0, 20.0];
        let corner = |i: usize| vec3(numbers[i % 8], numbers[i / 8 % 8], numbers[i / 64 % 8]);
        let triangles: Vec<_> = (0..512).map(|i| [corner(i), corner(i * 5 + 3), corner(i * 3 + 1)]).collect();
        let mesh = loose(&triangles);
        for (width, height) in [(40, 30), (0, 30), (40, 0)] {
            assert_eq!(
                draw(&mesh, &CAMERA, PictureSize { width, height }).depth.len(),
                (width * height) as usize
            );
        }
        assert!(outline(&Mesh::default(), &CAMERA, SIZE).iter().all(|&p| p == 0));
    }
}
