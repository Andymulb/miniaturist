//! Makes a figure from every raw model in a folder and looks whether it can be printed.
//!
//! `MINIATURIST_REFERENCE` names the folder that holds `models/`. Every PLY file in there, or in a folder below, is taken
//! for a raw model:
//!
//! ```sh
//! MINIATURIST_REFERENCE=/path cargo test --release -p miniaturist-figure --test raw_models -- --ignored --nocapture
//! ```

use std::{
    cell::RefCell,
    env, fs,
    mem::discriminant,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use miniaturist_figure::{Base, Cure, Finding, Maker, PrintReport, Recipe, Repair};
use miniaturist_geometry::files::{Format, read, write_stl};

#[test]
#[ignore = "needs raw models in MINIATURIST_REFERENCE"]
fn every_model_becomes_a_printable_figure() {
    let folder = env::var("MINIATURIST_REFERENCE").expect("MINIATURIST_REFERENCE");
    let files = ply_files(&Path::new(&folder).join("models"));
    assert!(!files.is_empty(), "no PLY file");
    for file in files {
        println!("{}", file.display());
        let mut maker = Maker::new(Arc::new(read(&fs::read(&file).unwrap(), Format::Ply).unwrap()));
        let mut report = check(&mut maker, &[]);
        for finding in &report.findings {
            let Some(suggestion) = finding.suggestion.and_then(Cure::repair) else { continue };
            let is_same = |other: &Finding| {
                discriminant(&other.kind) == discriminant(&finding.kind)
                    && other.at.distance(finding.at) < 1.0
            };
            let mut left = |repairs: &[Repair]| check(&mut maker, repairs).findings.into_iter().find(is_same);
            // If a thin part is still there after only it got thicker, everything close around it does.
            if let Some(left_once) = left(&[suggestion]) {
                let next = left_once.suggestion.and_then(Cure::repair);
                let is_cured = next.is_some_and(|next| left(&[suggestion, next]).is_none());
                assert!(is_cured, "{suggestion:?} and {next:?} don't cure {finding:?}");
            }
        }
        // All together, some get into each other's way, but fewer each time.
        let mut repairs = Vec::new();
        loop {
            let suggestions: Vec<Repair> =
                report.findings.iter().filter_map(|f| f.suggestion?.repair()).collect();
            if suggestions.is_empty() {
                break;
            }
            repairs.extend(&suggestions);
            report = check(&mut maker, &repairs);
            let left = report.findings.iter().filter(|finding| finding.suggestion.is_some()).count();
            assert!(left < suggestions.len(), "the suggestions lead nowhere: {report:?}");
        }
        assert!(report.passed, "{report:?}");
    }
}

/// Makes a figure, prints what came out and makes sure that its file can be printed.
fn check(maker: &mut Maker, repairs: &[Repair]) -> PrintReport {
    let base = Base { name: "Mo".into(), ..Base::default() };
    let recipe = Recipe { base, repairs: repairs.to_vec(), ..Recipe::default() };
    // When each step begins.
    let steps = RefCell::new(Vec::new());
    let write_down = |step| {
        steps.borrow_mut().push((step, Instant::now()));
        true
    };
    let figure = maker.make(&recipe, &write_down).unwrap();
    let ends = Instant::now();
    let steps = steps.take();
    let times = steps.iter().enumerate().map(|(i, &(step, begin))| {
        let end = steps.get(i + 1).map_or(ends, |&(_, begin)| begin);
        format!("{step:?} {:.1} s", (end - begin).as_secs_f32())
    });
    let report = &figure.report;
    println!(
        "  {} repairs: {} triangles, {:.1} cm³, thinnest leg {:.2?} mm, {} findings, {:?}, {}",
        repairs.len(),
        figure.finished.triangles.len(),
        report.volume / 1000.0,
        report.thinnest_leg.map(|(diameter, _)| diameter),
        report.findings.len(),
        figure.notes,
        times.collect::<Vec<_>>().join(", ")
    );
    let mut file = Vec::new();
    write_stl(&figure.finished, &mut file).unwrap();
    let read = read(&file, Format::Stl).unwrap();
    assert!(read.surface().is_closed(), "open after it was written to a file: {:?}", read.surface());
    assert_eq!(read.body_labels().1, 1);
    figure.report
}

fn ply_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(ply_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "ply") {
            files.push(path);
        }
    }
    files.sort();
    files
}
