//! Makes a 3D model from a cut-out photo, to try the generator without the app:
//!
//! ```sh
//! cargo run --release -p miniaturist-generate --example photo_to_mesh -- draft MODEL_FOLDER CUT_OUT.png SEED DRAFT
//! cargo run --release -p miniaturist-generate --example photo_to_mesh -- finish MODEL_FOLDER CUT_OUT.png DRAFT.json FINISHED
//! cargo run --release -p miniaturist-generate --example photo_to_mesh -- color MODEL_FOLDER CUT_OUT.png FINISHED.origin COLORED
//! ```
//!
//! Each writes a file for the next one, and OUT.ply to look at. `color` takes one more number to try other colours: 1, 2 ...

use std::{error::Error, fs, fs::File, time::Instant};

use miniaturist_generate::{CutOut, Draft, Origin, Progress, color, draft, files::Files, finish};
use miniaturist_geometry::{Mesh, files::write_ply};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [what, model, picture, from, out, attempt @ ..] = arguments.as_slice() else {
        return Err("see the top of examples/photo_to_mesh.rs for the arguments".into());
    };
    let files = Files::new(model);
    let picture = CutOut { rgba: image::open(picture)?.to_rgba8() };
    let start = Instant::now();
    let go_on = |Progress { done, of }| {
        println!("{done} of {of} after {:.1} s", start.elapsed().as_secs_f32());
        true
    };
    let mesh = match what.as_str() {
        "draft" => {
            let (draft, mesh) = draft(&files, &picture, from.parse()?, &go_on)?;
            fs::write(format!("{out}.json"), serde_json::to_vec(&draft)?)?;
            mesh
        }
        "finish" => {
            let draft: Draft = serde_json::from_slice(&fs::read(from)?)?;
            let (finished, mesh) = finish(&files, &picture, &draft, &go_on)?;
            fs::write(format!("{out}.origin"), Origin { draft, finished }.to_bytes())?;
            mesh
        }
        "color" => {
            let origin = Origin::from_bytes(&fs::read(from)?).ok_or("this isn't an origin")?;
            let attempt = attempt.first().map_or(Ok(0), |number| number.parse())?;
            color(&files, &picture, &origin, attempt, &go_on)?
        }
        _ => return Err("the first argument has to be draft, finish or color".into()),
    };
    save(&mesh, &format!("{out}.ply"))
}

fn save(mesh: &Mesh, path: &str) -> Result<(), Box<dyn Error>> {
    write_ply(mesh, File::create(path)?)?;
    println!("{path}: {} triangles", mesh.triangles.len());
    Ok(())
}
