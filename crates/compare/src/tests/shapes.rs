//! Made-up shapes, and photos of them.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3, vec3};
use image::GrayImage;
use miniaturist_geometry::{
    Mesh,
    picture::{Camera, PictureSize, outline},
    solid::hull,
};

pub const SIZE: PictureSize = PictureSize { width: 900, height: 600 };
/// What the file of a photo by [`Camera::around`] says: a 70 mm lens, but only two thirds of the film are used.
pub const FOCAL: Option<f32> = Some(70.0 * 600.0 / 900.0);
/// Where the tip of the right ear of [`animal`] is.
pub const EAR: Vec3 = vec3(30.0, -5.0, 72.0);

/// An egg with its middle and half of its size along each axis.
pub fn egg(middle: Vec3, half: Vec3) -> Mesh {
    const ROWS: u32 = 12;
    const COLUMNS: u32 = 20;
    let place = |row: u32, column: u32| {
        let (z, radius) = (PI * row as f32 / ROWS as f32).sin_cos();
        let around = Vec2::from_angle(TAU * column as f32 / COLUMNS as f32) * z;
        middle + around.extend(radius) * half
    };
    let positions = (0..=ROWS).flat_map(|row| (0..COLUMNS).map(move |column| place(row, column))).collect();
    let triangles = (0..ROWS)
        .flat_map(|row| {
            (0..COLUMNS).flat_map(move |column| {
                let next = (column + 1) % COLUMNS;
                let [a, b] = [column, next].map(|c| row * COLUMNS + c);
                [[a, a + COLUMNS, b], [b, a + COLUMNS, b + COLUMNS]]
            })
        })
        .collect();
    Mesh::new(positions, triangles)
}

/// An animal, 72 mm high, that looks a little to its left. Its right ear is `short` mm too short.
pub fn animal(short: f32) -> Mesh {
    let mut animal = without_tail(short);
    animal.append(&egg(vec3(-30.0, 4.0, 44.0), vec3(9.0, 3.0, 4.0)));
    animal
}

/// The same animal without its tail.
pub fn without_tail(short: f32) -> Mesh {
    let mut animal = Mesh::default();
    for (middle, half) in [
        // Body, neck, head and muzzle.
        (vec3(0.0, 0.0, 36.0), vec3(27.0, 11.0, 12.0)),
        (vec3(25.0, 1.0, 47.0), vec3(8.0, 7.0, 13.0)),
        (vec3(31.0, 3.0, 56.0), vec3(9.0, 7.0, 7.0)),
        (vec3(39.0, 7.0, 53.0), vec3(8.0, 4.0, 4.0)),
        // Legs.
        (vec3(17.0, 7.0, 15.0), vec3(4.0, 4.0, 15.0)),
        (vec3(20.0, -7.0, 15.0), vec3(4.0, 4.0, 15.0)),
        (vec3(-20.0, 7.0, 15.0), vec3(4.0, 4.0, 15.0)),
        (vec3(-16.0, -7.0, 15.0), vec3(4.0, 4.0, 15.0)),
        // Ears.
        (vec3(28.0, 9.0, 64.0), vec3(3.0, 2.0, 8.0)),
        (vec3(EAR.x, EAR.y, 64.0 - short / 2.0), vec3(3.0, 2.0, 8.0 - short / 2.0)),
    ] {
        animal.append(&egg(middle, half));
    }
    animal
}

/// A box between two opposite corners.
pub fn block(low: Vec3, high: Vec3) -> Mesh {
    let corners = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| {
        let pick = |axis: usize| if i >> axis & 1 == 0 { low[axis] } else { high[axis] };
        vec3(pick(0), pick(1), pick(2))
    });
    hull(&corners).unwrap()
}

/// A chair, 80 mm high. One of its front legs is `short` mm too short.
pub fn chair(short: f32) -> Mesh {
    let mut chair = Mesh::default();
    for (low, high) in [
        (vec3(-20.0, -20.0, 40.0), vec3(20.0, 20.0, 43.0)),
        (vec3(-20.0, -20.0, 43.0), vec3(-17.0, 20.0, 80.0)),
        (vec3(-20.0, -20.0, 0.0), vec3(-16.0, -16.0, 40.0)),
        (vec3(-20.0, 16.0, 0.0), vec3(-16.0, 20.0, 40.0)),
        (vec3(16.0, -20.0, short), vec3(20.0, -16.0, 40.0)),
        (vec3(16.0, 16.0, 0.0), vec3(20.0, 20.0, 40.0)),
    ] {
        chair.append(&block(low, high));
    }
    chair
}

/// A watering can, 50 mm high. Its whole handle is `moved` mm too close to it.
pub fn can(moved: f32) -> Mesh {
    let ring = |middle: Vec3, radius: f32| {
        (0..24).map(move |i| middle + (Vec2::from_angle(i as f32 / 24.0 * TAU) * radius).extend(0.0))
    };
    let mut can = Mesh::default();
    for (low, high) in [
        // Body and spout, each from one circle to another.
        (ring(Vec3::ZERO, 20.0), ring(vec3(0.0, 0.0, 44.0), 18.0)),
        (ring(vec3(12.0, 0.0, 10.0), 5.0), ring(vec3(42.0, 0.0, 50.0), 3.0)),
    ] {
        can.append(&hull(&low.chain(high).collect::<Vec<_>>()).unwrap());
    }
    let back = moved - 38.0;
    for (low, high) in [
        (vec3(back, -2.0, 36.0), vec3(-15.0, 2.0, 40.0)),
        (vec3(back, -2.0, 10.0), vec3(back + 4.0, 2.0, 40.0)),
        (vec3(back, -2.0, 10.0), vec3(-15.0, 2.0, 14.0)),
    ] {
        can.append(&block(low, high));
    }
    can
}

/// A photo of a figure from a side (0 from its right, 90 from the front) and from above, both in degrees.
pub fn shoot(figure: &Mesh, side: f32, above: f32) -> (GrayImage, Camera) {
    let camera = Camera::around(figure.bounds().unwrap(), side, above, SIZE);
    (outline(figure, &camera, SIZE), camera)
}
