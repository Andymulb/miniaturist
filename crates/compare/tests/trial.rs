//! The trial the comparison has to pass before the app may state differences in millimetres: on a figure 7 cm high, it
//! finds an ear that is 3 mm too short in 9 of 10 cases, with at most one false alarm in 10.
//!
//! The cases are too large for the repository. `MINIATURIST_REFERENCE` names the folder that holds `ruler/`:
//!
//! ```sh
//! MINIATURIST_REFERENCE=/path cargo test --release -p miniaturist-compare --test trial -- --ignored --nocapture
//! ```
//!
//! `MINIATURIST_CASES` picks another list than `dev.json`, `MINIATURIST_ONLY` the cases whose id contains a text, and
//! `MINIATURIST_EVERY` every n-th case. Only a whole list has to pass. What is told as a guess doesn't count. For real
//! photos the truth isn't known, so the trial prints what the comparison says and counts nothing.

use std::{collections::BTreeMap, env, fs, path::PathBuf, time::Instant};

use glam::{Mat3, Vec2, Vec3};
use miniaturist_compare::{Difference, Kind, PhotoOutline, compare};
use miniaturist_geometry::{
    Mesh,
    files::{self, Format},
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    id: String,
    kind: String,
    model: PathBuf,
    mask: PathBuf,
    focal_35mm: Option<f32>,
    truth: Truth,
}

#[derive(Deserialize)]
struct Truth {
    /// `None` for real photos.
    camera: Option<TrueCamera>,
    fault: Option<Fault>,
}

/// The camera that took the photo. `rotation` turns directions in the world into the camera's frame, which has X to
/// the right, Y down and Z along the line of sight.
#[derive(Deserialize)]
struct TrueCamera {
    position: Vec3,
    rotation: [[f32; 3]; 3],
    focal_px: f32,
    principal_px: Vec2,
}

#[derive(Deserialize)]
struct Fault {
    #[serde(rename = "type")]
    kind: String,
    size_mm: f32,
    at_mm: Vec3,
    /// How far the fault moves the outline in the photo.
    visible_mm: f32,
    /// False if that is too little to be found, for example an ear in front of the head.
    visible: bool,
}

impl TrueCamera {
    /// Where a place appears in the photo, and how many pixels a millimetre has there.
    fn project(&self, place: Vec3) -> (Vec2, f32) {
        let p = Mat3::from_cols_array_2d(&self.rotation).transpose() * (place - self.position);
        (self.principal_px + Vec2::new(p.x, p.y) * (self.focal_px / p.z), self.focal_px / p.z)
    }

    fn line_of_sight(&self) -> Vec3 {
        Vec3::from(self.rotation[2])
    }
}

/// What is counted for one group of cases.
#[derive(Default)]
struct Group {
    cases: usize,
    found: usize,
    unclear: usize,
    with_false_alarm: usize,
    size_errors: Vec<f32>,
}

/// A report belongs to a fault if it lies within this distance of it in the photo.
const NEAR_MM: f32 = 5.0;

#[test]
#[ignore = "needs the test cases and several minutes"]
fn finds_short_ears_without_crying_wolf() {
    let folder =
        PathBuf::from(env::var("MINIATURIST_REFERENCE").expect("MINIATURIST_REFERENCE")).join("ruler");
    let list = env::var("MINIATURIST_CASES").unwrap_or_else(|_| "dev.json".into());
    let only = env::var("MINIATURIST_ONLY").unwrap_or_default();
    let every = env::var("MINIATURIST_EVERY").map_or(1, |n| n.parse().unwrap());
    let cases: Vec<Case> = serde_json::from_slice(&fs::read(folder.join(&list)).unwrap()).unwrap();

    let mut groups = BTreeMap::<String, Group>::new();
    let mut directions = Vec::new();
    let mut seconds = Vec::new();
    for case in cases.iter().filter(|c| c.id.contains(&only)).step_by(every) {
        let model = read_model(&folder.join(&case.model));
        let mask = image::open(folder.join(&case.mask)).unwrap().into_luma8();
        let started = Instant::now();
        let photo = PhotoOutline { mask: &mask, focal_35mm: case.focal_35mm };
        let result = compare(&model, &[photo], &|| false).unwrap().photos.remove(0);
        seconds.push(started.elapsed().as_secs_f32());

        let Some(camera) = &case.truth.camera else {
            println!("{:<40} {:?}, error {:.2} mm", case.id, result.verdict, result.error);
            for d in &result.differences {
                println!(
                    "    {:?} {:.1} mm at {:.0} in the photo, {:.1} on the figure{}",
                    d.kind,
                    d.size,
                    d.in_photo,
                    d.on_figure,
                    if d.is_sure { "" } else { " (unsure)" }
                );
            }
            continue;
        };
        let seen = -Vec3::from(result.camera.from_world.matrix3.transpose().z_axis);
        directions.push(seen.angle_between(camera.line_of_sight()).to_degrees());

        let sure: Vec<&Difference> = result.differences.iter().filter(|d| d.is_sure).collect();
        let (name, at_fault): (String, Vec<&Difference>) = match &case.truth.fault {
            Some(fault) => {
                let (place, px_per_mm) = camera.project(fault.at_mm);
                let kind = if fault.kind == "missing" { Kind::Missing } else { Kind::Extra };
                let is_hit =
                    |d: &&Difference| d.kind == kind && d.in_photo.distance(place) < NEAR_MM * px_per_mm;
                let hits = sure.iter().copied().filter(is_hit).collect();
                let visible = if fault.visible { "visible" } else { "not visible" };
                (format!("{:.1} mm {}, {visible}", fault.size_mm, fault.kind), hits)
            }
            None => ("no fault".into(), Vec::new()),
        };
        let false_alarms = sure.len() - at_fault.len();
        for name in [name.clone(), format!("{name}, {}", case.kind)] {
            let group = groups.entry(name).or_default();
            group.cases += 1;
            group.found += usize::from(!at_fault.is_empty());
            group.unclear += usize::from(!result.verdict.is_clear());
            group.with_false_alarm += usize::from(false_alarms > 0);
            if let (Some(hit), Some(fault)) = (at_fault.first(), &case.truth.fault) {
                group.size_errors.push((hit.size - fault.visible_mm).abs());
            }
        }
        println!(
            "{:<44} {:<9} {:>5.1} s  direction {:>5.1}°  error {:.2} mm  found {}  false alarms {false_alarms}  {}",
            case.id,
            format!("{:?}", result.verdict),
            seconds.last().unwrap(),
            directions.last().unwrap(),
            result.error,
            at_fault.len(),
            sure.iter().map(|d| format!("{:?} {:.1}", d.kind, d.size)).collect::<Vec<_>>().join(", "),
        );
    }

    if groups.is_empty() {
        return;
    }
    println!("\n{:<34} cases  found  unclear  false alarm  size off by (median)", "group");
    for (name, g) in &mut groups {
        let share = |n: usize| 100.0 * n as f32 / g.cases as f32;
        println!(
            "{name:<34} {:>5} {:>5.0}% {:>7.0}% {:>11.0}%  {:.2} mm",
            g.cases,
            share(g.found),
            share(g.unclear),
            share(g.with_false_alarm),
            median(&mut g.size_errors)
        );
    }
    println!(
        "direction off by {:.1}° (median), {:.1}° (worst)",
        median(&mut directions),
        directions.last().unwrap()
    );
    println!("time {:.1} s (median), {:.1} s (worst)", median(&mut seconds), seconds.last().unwrap());

    if every > 1 || !only.is_empty() {
        return;
    }
    for kind in ["outline", "photo"] {
        let short = &groups[&format!("3.0 mm missing, visible, {kind}")];
        let fine = &groups[&format!("no fault, {kind}")];
        assert!(short.found * 10 >= short.cases * 9, "{kind}: found {} of {}", short.found, short.cases);
        assert!(
            fine.with_false_alarm * 10 <= fine.cases,
            "{kind}: {} false alarms in {} cases without a fault",
            fine.with_false_alarm,
            fine.cases
        );
    }
}

fn read_model(path: &std::path::Path) -> Mesh {
    files::read(&fs::read(path).unwrap(), Format::Ply).unwrap()
}

/// Sorts the values and returns the middle one, or 0 if there are none.
fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or_default()
}
