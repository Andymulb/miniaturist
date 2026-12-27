//! Shapes for tests.

use std::sync::Arc;

use miniaturist_figure::{Base, Figure, Maker, Method, Piece, Recipe};
use miniaturist_geometry::{
    Mesh,
    glam::{Vec3, vec3},
    solid::union,
};

use crate::fine::refine;

/// A shape with a filament for each triangle.
pub(crate) struct Painted {
    pub mesh: Mesh,
    pub pieces: Vec<Piece>,
    pub filaments: Vec<u8>,
}

/// A flat sheet of `side` x `side` squares of 1 mm², all of it figure. `filament` is asked for each square.
pub(crate) fn sheet(side: u32, filament: impl Fn(u32, u32) -> u8) -> Painted {
    let row = side + 1;
    let positions = (0..row * row).map(|i| vec3((i % row) as f32, (i / row) as f32, 0.0)).collect();
    let squares = || (0..side * side).map(|i| (i % side, i / side));
    let triangles = squares().flat_map(|(x, y)| {
        let corner = y * row + x;
        [[corner, corner + 1, corner + 1 + row], [corner, corner + 1 + row, corner + row]]
    });
    let triangles: Vec<_> = triangles.collect();
    let filaments = squares().flat_map(|(x, y)| [filament(x, y); 2]).collect();
    Painted {
        mesh: Mesh::new(positions, triangles.clone()),
        pieces: vec![Piece::Figure; triangles.len()],
        filaments,
    }
}

/// Layers of 0.2 mm, with a block of 5 x 5 mm in each for every filament that is in it.
pub(crate) fn tower(layers: &[&[u8]]) -> Painted {
    let mut painted = Painted { mesh: Mesh::default(), pieces: Vec::new(), filaments: Vec::new() };
    for (number, layer) in layers.iter().enumerate() {
        for &filament in *layer {
            let corner = vec3(10.0 * f32::from(filament), 0.0, 0.2 * number as f32);
            let block = block(corner, corner + vec3(5.0, 5.0, 0.2));
            painted.filaments.extend(vec![filament; block.triangles.len()]);
            painted.mesh.append(&block);
        }
    }
    painted.pieces = vec![Piece::Figure; painted.filaments.len()];
    painted
}

/// A finished figure on a base with a name: a body on four legs. `filament` is asked for the highest corner of each triangle.
pub(crate) fn on_base(name: &str, filament: impl Fn(Vec3, Piece) -> u8) -> Painted {
    let recipe = Recipe { base: Base { name: name.into(), ..Base::default() }, ..Recipe::default() };
    let figure = Maker::new(Arc::new(animal())).make(&recipe, &|_| true).unwrap();
    let (mesh, pieces) = (figure.finished, figure.pieces);
    let top = |&triangle: &[u32; 3]| {
        let corners = mesh.corners(triangle).into_iter();
        corners.max_by(|a, b| a.z.total_cmp(&b.z)).unwrap()
    };
    let filaments = mesh.triangles.iter().zip(&pieces).map(|(t, &piece)| filament(top(t), piece)).collect();
    Painted { mesh, pieces, filaments }
}

/// A raw model with its colours, and the figure from it.
pub(crate) struct Figured {
    pub raw: Mesh,
    pub figure: Figure,
}

/// The same animal, turned on a base with a name. `colour` is asked for each point of the raw model.
pub(crate) fn figured(colour: impl Fn(Vec3) -> [u8; 3]) -> Figured {
    figured_as(colour, |_| {})
}

/// The same with a change to the recipe.
pub(crate) fn figured_as(colour: impl Fn(Vec3) -> [u8; 3], change: impl Fn(&mut Recipe)) -> Figured {
    let mut raw = animal();
    // Fine enough to hold a marking.
    let mut labels = vec![(); raw.triangles.len()];
    refine(&mut raw, &mut labels, |()| true, 0.7);
    raw.colors = raw.positions.iter().map(|&at| colour(at)).collect();
    let mut recipe = Recipe { base: Base { name: "Mo".into(), ..Base::default() }, ..Recipe::default() };
    recipe.placement.turn = 90.0;
    (recipe.method, recipe.height_mm) = (Method::PrintService, 40.0);
    change(&mut recipe);
    let figure = Maker::new(Arc::new(raw.clone())).make(&recipe, &|_| true).unwrap();
    Figured { raw, figure }
}

/// A body on four legs.
fn animal() -> Mesh {
    let leg = |x: f32, y: f32| block(vec3(x - 5.0, y - 5.0, 0.0), vec3(x + 5.0, y + 5.0, 35.0));
    let legs = [leg(-25.0, -10.0), leg(-25.0, 10.0), leg(25.0, -10.0), leg(25.0, 10.0)];
    let body = block(vec3(-35.0, -16.0, 30.0), vec3(35.0, 16.0, 60.0));
    let [a, b, c, d] = &legs;
    union(&[&body, a, b, c, d]).unwrap()
}

pub(crate) fn block(from: Vec3, to: Vec3) -> Mesh {
    let corner = |i: u32| {
        let pick = |bit: u32, low, high| if i >> bit & 1 == 0 { low } else { high };
        vec3(pick(0, from.x, to.x), pick(1, from.y, to.y), pick(2, from.z, to.z))
    };
    let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let triangles = sides.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]);
    Mesh::new((0..8).map(corner).collect(), triangles.collect())
}
