//! Compares every stage with the original, TRELLIS.2 in Python, computed in 32 bit. In 16 bit, as the app runs, rounding
//! alone sends both of them other ways, so there is nothing to compare number by number.
//!
//! `MINIATURIST_REFERENCE` names the folder that holds `generate/` and `colours/`, whose READMEs say how they were made.
//! `MINIATURIST_MODEL` names the folder with the files of `MODEL` and `COLOR_MODEL`. The whole run takes minutes and 11 GB of memory:
//!
//! ```sh
//! MINIATURIST_REFERENCE=/path MINIATURIST_MODEL=/path cargo test --release -p miniaturist-generate original -- \
//!     --ignored --nocapture --test-threads 1
//! ```

use std::{cell::RefCell, collections::HashMap, env, path::PathBuf, sync::Mutex};

use candle_core::{DType, Device, Tensor};
use image::RgbImage;
use kiddo::{ImmutableKdTree, SquaredEuclidean};
use miniaturist_geometry::glam::Vec3;

use crate::{
    CutOut, Draft, Error, Latent, Origin, Progress, color,
    color::colors_at,
    decoder, draft, encoder,
    files::{COLOR_FLOW, COLOR_MODEL, Files, MODEL, PICTURE_CHECK},
    finish,
    flow::{self, Flow},
    layers::fetch,
    noise::Noise,
    nudity, picture,
    steps::{Run, side_by_side},
    surface,
    voxels::Voxel,
    weights::Weights,
};

/// The seed of the whole run of the original.
const SEED: u32 = 7;

/// Only one test at a time may use the graphics chip and its memory.
static ALONE: Mutex<()> = Mutex::new(());

fn folder(variable: &str) -> PathBuf {
    env::var(variable).expect(variable).into()
}

fn reference(file: &str) -> PathBuf {
    folder("MINIATURIST_REFERENCE").join("generate").join(file)
}

fn cut_out() -> CutOut {
    CutOut { rgba: image::open(reference("cut-out.png")).unwrap().to_rgba8() }
}

fn on_black() -> RgbImage {
    picture::on(&picture::subject(&cut_out().rgba).unwrap(), 0)
}

/// The shape and the colours of one subject in `colours/`.
fn stored_colors(subject: &str, file: &str) -> Weights {
    let folder = folder("MINIATURIST_REFERENCE").join("colours").join(subject);
    Weights::open(&folder.join(file).with_extension("safetensors")).unwrap()
}

fn stored(file: &str) -> Weights {
    Weights::open(&reference(file)).unwrap()
}

fn numbers(file: &Weights, name: &str) -> Vec<f32> {
    file.get_as(name, DType::F32, &Device::Cpu).unwrap().flatten_all().unwrap().to_vec1().unwrap()
}

/// Rows of the object's number, always 0, and three coordinates.
fn places(file: &Weights, name: &str) -> Vec<Voxel> {
    let rows = file.get(name, &Device::Cpu).unwrap().to_vec2::<i32>().unwrap();
    rows.iter().map(|r| [r[1], r[2], r[3]]).collect()
}

/// |a - b| / |b|
fn relative(a: &[f32], b: &[f32]) -> f64 {
    assert_eq!(a.len(), b.len());
    let square = |v: f64| v * v;
    let far: f64 = a.iter().zip(b).map(|(a, b)| square(*a as f64 - *b as f64)).sum();
    (far / b.iter().map(|b| square(*b as f64)).sum::<f64>()).sqrt()
}

fn largest(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0., f32::max)
}

#[test]
#[ignore = "needs MINIATURIST_REFERENCE"]
fn picture_and_noise() {
    let parts = stored("parts.safetensors");
    let ready = on_black();
    let want: Vec<u8> = parts.get("picture", &Device::Cpu).unwrap().flatten_all().unwrap().to_vec1().unwrap();
    assert!(*ready.as_raw() == want, "the prepared picture differs");
    let far = largest(&picture::pixels(&ready, 512, &encoder::LOOK), &numbers(&parts, "pixels512"));
    println!("pixels at 512: at most {far:.1e} off");
    assert!(far < 5e-7);
    let mut noise = Noise::new(SEED);
    for name in ["noise_structure", "noise512", "noise1024"] {
        let want = numbers(&parts, name);
        let far = largest(&noise.take(want.len()), &want);
        println!("{name}: at most {far:.1e} off");
        assert!(far < 5e-7);
    }
}

#[test]
#[ignore = "needs MINIATURIST_REFERENCE"]
fn mesh_of_voxels() {
    let whole = stored("whole.safetensors");
    let mesh = surface::mesh(&places(&whole, "voxels1024"), &numbers(&whole, "values1024"), 1024);
    let triangles: Vec<i32> =
        whole.get("triangles", &Device::Cpu).unwrap().flatten_all().unwrap().to_vec1().unwrap();
    let ours = mesh.triangles.as_flattened();
    assert!(ours.iter().copied().eq(triangles.iter().map(|i| *i as u32)), "the triangles differ");
    let points: Vec<f32> = mesh.positions.iter().flat_map(|p| p.to_array()).collect();
    let far = largest(&points, &numbers(&whole, "vertices"));
    println!("{} triangles equal, points at most {far:.1e} off", mesh.triangles.len());
    assert!(far < 1e-6);
}

/// The original is timm with the resize of Pillow. The tiny network computes the same in every run of the app.
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn picture_check() {
    let _alone = ALONE.lock();
    let files = Files::new(folder("MINIATURIST_MODEL"));
    let (file, subject) = (files.open(&PICTURE_CHECK).unwrap(), picture::subject(&cut_out().rgba).unwrap());
    let sure = nudity::probability(&file, &subject, &Device::new_metal(0).unwrap()).unwrap();
    println!("nudity: {sure:.7}");
    assert!((sure - 0.0595016).abs() < 1e-6);
}

/// The short networks, each from the original's own input. The long ones follow in [`whole_run`].
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn encoder_and_shape_decoder() {
    let _alone = ALONE.lock();
    let (files, whole) = (Files::new(folder("MINIATURIST_MODEL")), stored("whole.safetensors"));
    let run = Run::start(&files, true, &|_| true).unwrap();
    let ready = on_black();
    for size in [512, 1024] {
        let tokens = fetch(&run.tokens(&ready, size).unwrap(), "image encoder").unwrap();
        let far = relative(&tokens, &numbers(&whole, &format!("tokens{size}")));
        println!("tokens at {size}: {far:.1e} off");
        assert!(far < 1e-4);
    }

    let rough = run.refine(places(&whole, "voxels32"), &numbers(&whole, "latent512")).unwrap();
    assert!(rough == places(&whole, "voxels64"));

    let latent = numbers(&whole, "latent1024");
    let (levels, values) = run.shape_decoder().unwrap().decode(&places(&whole, "voxels64"), &latent).unwrap();
    let voxels = &levels.last().unwrap().voxels;
    let row: HashMap<&Voxel, usize> = voxels.iter().enumerate().map(|(i, v)| (v, i)).collect();
    let (want, want_values) = (places(&whole, "voxels1024"), numbers(&whole, "values1024"));
    let same: Vec<f64> = (want.iter().zip(want_values.as_chunks::<7>().0))
        .filter_map(|(v, want)| row.get(v).map(|j| relative(&values[j * 7..j * 7 + 7], want)))
        .collect();
    let share = |count: usize| count as f64 / want.len() as f64;
    // a voxel more or less changes the numbers of those around it
    let (found, close) = (share(same.len()), share(same.iter().filter(|far| **far < 1e-3).count()));
    println!(
        "{} fine voxels: {:.4} % found, {:.4} % with the same numbers",
        want.len(),
        found * 100.,
        close * 100.
    );
    assert!(found >= 0.9999 && close >= 0.999 && share(voxels.len()) <= 1.0001);
}

/// From the photo to the finished mesh. It proves the two flow networks for the shape, the one for the structure and its
/// decoder, the guidance, and the order of all steps.
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn whole_run() {
    let _alone = ALONE.lock();
    let (files, whole) = (Files::new(folder("MINIATURIST_MODEL")), stored("whole.safetensors"));
    let last = RefCell::new(Progress { done: 0, of: 1 });
    let go_on = |progress| {
        *last.borrow_mut() = progress;
        true
    };
    let run = Run::start(&files, true, &go_on).unwrap();
    let (draft, _) = run.draft(&cut_out(), SEED).unwrap();
    assert_eq!(*last.borrow(), Progress { done: 46, of: 46 });
    let voxels: Vec<Voxel> = draft.voxels.iter().map(|v| v.map(i32::from)).collect();
    assert!(voxels == places(&whole, "voxels32"), "the structure differs");
    let far = relative(draft.latent.as_flattened(), &numbers(&whole, "latent512"));
    println!("{} rough voxels equal; their latent {far:.1e} off", voxels.len());
    assert!(far < 1e-3);

    let (latent, mesh) = run.finish(&cut_out(), &draft).unwrap();
    let voxels: Vec<Voxel> = latent.voxels.iter().map(|v| v.map(i32::from)).collect();
    assert!(voxels == places(&whole, "voxels64"), "the places of the finished model differ");
    let far = relative(latent.latent.as_flattened(), &numbers(&whole, "latent1024"));
    println!("{} voxels equal; their latent {far:.1e} off", voxels.len());
    assert!(far < 1e-3);
    assert_eq!(*last.borrow(), Progress { done: 24, of: 24 });
    let points = numbers(&whole, "vertices");
    let points = points.as_chunks::<3>().0;
    let ours: Vec<[f32; 3]> = mesh.positions.iter().map(Vec3::to_array).collect();
    for (name, from, to) in [("ours", ours.as_slice(), points), ("the original's", points, ours.as_slice())] {
        let tree = ImmutableKdTree::<f32, 3>::new_from_slice(to).unwrap();
        let far = |p: &[f32; 3]| {
            tree.query(p).nearest_one::<SquaredEuclidean<f32>>().execute().distance.sqrt() * 1024.
        };
        let near = from.iter().filter(|p| far(p) < 0.01).count() as f64 / from.len() as f64;
        println!("{:.4} % of {name} {} points are at most 0.01 cells off", near * 100., from.len());
        assert!(near >= 0.999);
    }
    let want = whole.get("triangles", &Device::Cpu).unwrap().dim(0).unwrap();
    println!("{} triangles, the original {want}", mesh.triangles.len());
    assert!(mesh.triangles.len().abs_diff(want) < want / 1000);
}

/// How far two sets of colours lie apart, in steps of 1/255: on average and at most.
fn apart(a: &[[u8; 3]], b: &[[u8; 3]]) -> (f64, u8) {
    assert_eq!(a.len(), b.len());
    let steps = || a.as_flattened().iter().zip(b.as_flattened()).map(|(a, b)| a.abs_diff(*b));
    (steps().map(f64::from).sum::<f64>() / (3 * a.len()) as f64, steps().max().unwrap())
}

/// The colours that the original's numbers give at the points.
fn wanted_colors(file: &Weights) -> Vec<[u8; 3]> {
    let values = numbers(file, "at_vertices");
    values.as_chunks::<6>().0.iter().map(|v| [v[0], v[1], v[2]].map(|v| (v * 255.) as u8)).collect()
}

/// The two networks for colours, each step from the original's own input.
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn colors_step_by_step() {
    let _alone = ALONE.lock();
    let files = Files::new(folder("MINIATURIST_MODEL"));
    let run = Run::start(&files, true, &|_| true).unwrap();
    let device = &run.device;
    for subject in ["goat_s7", "deer_s42"] {
        let want = stored_colors(subject, "colours1024");
        let voxels = places(&want, "latent_voxels");
        let shape = numbers(&want, "shape_latent");
        let normal: Vec<f32> = decoder::SHAPE.normalise(&shape).into_iter().map(|v| v as f32).collect();
        let far = largest(&normal, &numbers(&want, "shape_normalised"));
        println!("{subject}: the normalised shape is at most {far:.1e} off");
        assert!(far < 1e-6);

        let tokens =
            stored_colors(subject, "tokens").get_as("tokens1024", DType::F32, device).unwrap().squeeze(0);
        let tokens = tokens.unwrap();
        let network = Flow::load(&files.open(&COLOR_FLOW).unwrap(), DType::F32, device).unwrap();
        let rotary = flow::places(&voxels, device).unwrap();
        let far = (0..12).map(|i| {
            let x = side_by_side(&numbers(&want, &format!("step{i:02}.x")), &normal);
            let x = Tensor::from_vec(x, (voxels.len(), 64), device).unwrap();
            let time = f64::from(numbers(&want, &format!("step{i:02}.time"))[0]) / 1000.;
            let ours = fetch(&network.forward(&x, time, &tokens, &rotary).unwrap(), "flow network").unwrap();
            relative(&ours, &numbers(&want, &format!("step{i:02}.direction")))
        });
        let far = far.fold(0., f64::max);
        println!("{subject}: a pass is at most {far:.1e} off");
        assert!(far < 1e-3);
        drop(network);

        let noise = numbers(&want, "step00.x");
        let latent = run.color_latent(&COLOR_FLOW, &voxels, &shape, &tokens, noise).unwrap();
        let far = relative(&latent, &numbers(&want, "colour_latent"));
        println!("{subject}: after all 12 passes, the latent is {far:.1e} off");
        assert!(far < 1e-3);

        let mut levels: Vec<decoder::Children> = vec![];
        for i in 0..4 {
            let parents = levels.last().map_or(&voxels, |children| &children.voxels);
            levels.push(decoder::grow(parents, &numbers(&want, &format!("level{i}.children"))).unwrap());
        }
        let fine = &levels[3].voxels;
        assert!(*fine == places(&want, "voxels"), "the places of the colours differ");
        let latent = numbers(&want, "colour_latent");
        let values = run.color_decoder().unwrap().follow(&voxels, &latent, &levels).unwrap();
        let far = largest(&values, &numbers(&want, "raw")) * 127.5;
        println!("{subject}: the decoder is at most {far:.1e} steps of 1/255 off");
        assert!(far < 0.1);

        let points = numbers(&want, "vertices");
        let points: Vec<Vec3> = points.as_chunks::<3>().0.iter().copied().map(Vec3::from).collect();
        let ours = colors_at(&points, fine, &numbers(&want, "raw"), 1024);
        let (mean, most) = apart(&ours, &wanted_colors(&want));
        println!("{subject}: the colours at the points are {mean:.1e} steps off, at most {most}");
        assert!(mean < 1e-3 && most <= 1);
    }
}

/// From the photo and the stored shape to the colours, with our own picture, random numbers and voxels.
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn colors_of_a_finished_model() {
    let _alone = ALONE.lock();
    let (files, whole) = (Files::new(folder("MINIATURIST_MODEL")), stored("whole.safetensors"));
    let last = RefCell::new(Progress { done: 0, of: 1 });
    let go_on = |progress| {
        *last.borrow_mut() = progress;
        true
    };
    let part = |voxels: &str, latent: &str| {
        let voxels = places(&whole, voxels).iter().map(|v| v.map(|a| a as u8)).collect();
        (voxels, numbers(&whole, latent).as_chunks().0.to_vec())
    };
    let ((voxels, latent), finished) = (part("voxels32", "latent512"), part("voxels64", "latent1024"));
    let origin = Origin {
        draft: Draft { seed: SEED, voxels, latent },
        finished: Latent { voxels: finished.0, latent: finished.1 },
    };
    let mesh = Run::start(&files, true, &go_on).unwrap().color(&cut_out(), &origin, 0).unwrap();
    assert_eq!(*last.borrow(), Progress { done: 15, of: 15 });
    let want = stored_colors("goat_s7", "colours1024");
    // a voxel more or less changes the order, so the points are compared by their place
    let row: HashMap<[i32; 3], usize> =
        numbers(&want, "vertices").as_chunks::<3>().0.iter().enumerate().map(|(i, p)| (cell(p), i)).collect();
    let wanted = wanted_colors(&want);
    let pairs = mesh
        .positions
        .iter()
        .zip(&mesh.colors)
        .filter_map(|(p, c)| Some((*c, wanted[*row.get(&cell(&p.to_array()))?])));
    let (ours, wanted): (Vec<_>, Vec<_>) = pairs.unzip();
    let (mean, most) = apart(&ours, &wanted);
    let found = ours.len() as f64 / mesh.positions.len() as f64;
    println!(
        "{:.4} % of the points found; their colours are {mean:.3} steps off, at most {most}",
        found * 100.
    );
    assert!(found > 0.999 && mean < 0.1);
}

/// A place in hundredths of a cell of the finished model.
fn cell(point: &[f32; 3]) -> [i32; 3] {
    point.map(|a| (a * 102_400.).round() as i32)
}

/// As the app runs it, in 16 bit.
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn the_same_draft_again() {
    let _alone = ALONE.lock();
    let files = Files::new(folder("MINIATURIST_MODEL"));
    let once = draft(&files, &cut_out(), 1, &|_| true).unwrap();
    assert!(once == draft(&files, &cut_out(), 1, &|_| true).unwrap());
    let stopped = draft(&files, &cut_out(), 1, &|progress| progress.done < 3);
    assert!(matches!(stopped, Err(Error::Stopped)));
}

/// Colours come later than the model, so the shape has to be the same again, byte for byte.
#[test]
#[ignore = "needs MINIATURIST_REFERENCE and MINIATURIST_MODEL"]
fn the_same_model_and_colors_again() {
    let _alone = ALONE.lock();
    let files = Files::new(folder("MINIATURIST_MODEL"));
    let (draft, _) = draft(&files, &cut_out(), 1, &|_| true).unwrap();
    let (finished, plain) = finish(&files, &cut_out(), &draft, &|_| true).unwrap();
    let origin = Origin { draft, finished };
    let (again, mesh) = finish(&files, &cut_out(), &origin.draft, &|_| true).unwrap();
    assert!(again == origin.finished && mesh == plain);
    let mut colored = color(&files, &cut_out(), &origin, 0, &|_| true).unwrap();
    assert!(colored == color(&files, &cut_out(), &origin, 0, &|_| true).unwrap());
    let others = color(&files, &cut_out(), &origin, 1, &|_| true).unwrap();
    println!("another attempt is {:.1} steps off", apart(&colored.colors, &others.colors).0);
    assert!(others.colors != colored.colors);
    colored.colors.clear();
    assert!(colored == plain);
}

#[test]
#[ignore = "needs MINIATURIST_MODEL"]
fn the_files_are_the_right_ones() {
    let files = Files::new(folder("MINIATURIST_MODEL"));
    for file in MODEL.into_iter().chain(COLOR_MODEL) {
        file.check(&files.path(&file)).unwrap();
        assert!(file.is_in(&folder("MINIATURIST_MODEL")), "{} has another size", file.name);
    }
}
