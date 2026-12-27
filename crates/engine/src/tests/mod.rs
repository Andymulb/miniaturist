//! Tests of the whole engine with a workshop that makes a simple figure at once.

mod colours;
mod confirmed;
mod door;
mod drafts;
mod facts;
mod history;
mod network;
mod now;
mod photo_colours;
mod real;
mod reports;
mod served;
mod server;
mod stand;
mod types;
mod web;
mod work;

use std::{
    fs::{self, File},
    net::Ipv4Addr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread::sleep,
    time::{Duration, Instant},
};

use image::{GrayImage, Rgba, RgbaImage};
use miniaturist_compare::{CompareError, Comparison, Difference, Kind, PhotoOutline, PhotoResult, Verdict};
use miniaturist_figure::{
    BasePlan, BaseShape, Cure, Figure, FigureError, Finding, FindingKind, FootState, Method, NamePlan, Note,
    Part, Piece, PrintReport, Recipe, Repair, Severity, Stand, Standing, StandingFoot, Step, Trial,
};
use miniaturist_geometry::{
    Mesh, files,
    glam::{Affine3A, Quat, Vec2, Vec3, vec3},
    picture::Camera,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    Answer, Caller, Engine, ai::Ai, engine::Times, operations::Operation, screen::Screen, work::lock,
    workshop::Workshop,
};

/// Long enough even on a very busy computer.
const PATIENCE: Duration = Duration::from_secs(300);

/// An engine in a folder of its own.
struct Lab {
    folder: TempDir,
    workshop: Arc<QuickWorkshop>,
    engine: Arc<Engine>,
}

impl Lab {
    fn new() -> Self {
        Self::with_times(Times::default())
    }

    fn with_times(times: Times) -> Self {
        Self::with(times, |_| {})
    }

    fn with(times: Times, change: impl Fn(&mut Ai)) -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("home")).unwrap();
        let workshop = Arc::new(QuickWorkshop::default());
        let mut ai = drafts::quick_ai(folder.path());
        change(&mut ai);
        let engine = open(folder.path().join("home"), &workshop, ai, times).unwrap();
        Self { folder, workshop, engine }
    }

    /// Ends the engine and starts another one, as after a crash.
    fn restart(self) -> Self {
        let Self { folder, workshop, engine } = self;
        let times = engine.times;
        drop(engine);
        let mut next = None;
        // Programs that other tests are just starting can hold the old lock for a moment.
        until(|| {
            next = open(folder.path().join("home"), &workshop, drafts::quick_ai(folder.path()), times).ok();
            next.is_some()
        });
        Self { folder, workshop, engine: next.unwrap() }
    }

    /// Runs an operation for the person and waits for the end.
    fn run(&self, name: &str, input: Value) -> Answer {
        self.run_for(&Caller::Person, name, input, PATIENCE)
    }

    /// Runs an operation that has to work.
    fn succeed(&self, name: &str, input: Value) -> Answer {
        let answer = self.run(name, input);
        assert!(!answer.failed && answer.work.is_none(), "{answer:?}");
        answer
    }

    /// Runs an operation that has to be refused, and returns the reason.
    fn refuse(&self, name: &str, input: Value) -> String {
        let answer = self.run(name, input);
        assert!(answer.failed, "{answer:?}");
        answer.text
    }

    /// Starts something that makes a figure of this height, and returns the work as soon as that has begun.
    fn begin(&self, name: &str, input: Value, height: f32) -> String {
        let work = self.run_for(&Caller::agent("Codex"), name, input, Duration::ZERO).work.unwrap();
        until(|| lock(&self.workshop.begun).contains(&height));
        work
    }

    fn run_for(&self, by: &Caller, name: &str, input: Value, patience: Duration) -> Answer {
        self.engine.run(Operation::parse(name, input).unwrap(), by, patience)
    }

    /// Path of a small model.
    fn model(&self) -> PathBuf {
        self.model_of(20.0)
    }

    /// Path of a model with the same name, but another width. Its figure is wider by the same amount.
    fn model_of(&self, width: f32) -> PathBuf {
        let path = self.folder.path().join("luna.stl");
        files::write_stl(&cuboid(Vec3::ZERO, vec3(width, 10.0, 30.0)), File::create(&path).unwrap()).unwrap();
        path
    }

    /// Path of a photo with a transparent background.
    fn cut_out(&self) -> PathBuf {
        self.cut_out_of(80, "luna.png")
    }

    fn cut_out_of(&self, size: u32, name: &str) -> PathBuf {
        let (width, height) = (size / 4..size * 3 / 4, size / 8..size * 7 / 8);
        self.picture(size, name, |x, y| if width.contains(&x) && height.contains(&y) { 255 } else { 0 })
    }

    /// Path of a square picture that is as transparent as `alpha` says.
    fn picture(&self, size: u32, name: &str, alpha: impl Fn(u32, u32) -> u8) -> PathBuf {
        let path = self.folder.path().join(name);
        RgbaImage::from_fn(size, size, |x, y| Rgba([120, 90, 60, alpha(x, y)])).save(&path).unwrap();
        path
    }

    /// A project with a model and a photo. Returns its id.
    fn project(&self) -> String {
        let answer =
            self.succeed("create_project", json!({"name": "Luna", "files": [self.model(), self.cut_out()]}));
        answer.data["project"].as_str().unwrap().into()
    }

    fn recipe(&self, id: &str) -> Recipe {
        self.engine.load(id).unwrap().state().recipe.clone()
    }

    fn file(&self, id: &str, name: &str) -> PathBuf {
        self.engine.folder(id).join(name)
    }
}

fn open(home: PathBuf, workshop: &Arc<QuickWorkshop>, ai: Ai, times: Times) -> std::io::Result<Arc<Engine>> {
    let screen = Screen {
        show_page: |_| {},
        open_in_slicer: |_| Some("TestSlicer"),
        first_slicer: || None,
        reveal: |_| true,
    };
    Engine::open_with(home, Box::new(workshop.clone()), ai, screen, times, Ipv4Addr::LOCALHOST)
}

/// Waits for something that another thread does.
pub(crate) fn until(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < PATIENCE, "it never happened");
        sleep(Duration::from_millis(2));
    }
}

/// Makes a block as high as the recipe says. One of its legs is too thin. A print service prints it all the same, but
/// warns of this leg and of two more parts. Every repair that thickens something cures one problem. There is something
/// thin to take off in the upper half, up to a height of 100 mm. The name on the base asks for something special: with
/// "hidden", each problem shows only once the one before it is cured.
#[derive(Default)]
struct QuickWorkshop {
    /// Heights of all figures that were begun and finished.
    begun: Mutex<Vec<f32>>,
    made: Mutex<Vec<f32>>,
    /// Figures aren't finished while this is set.
    is_slow: AtomicBool,
    verdict: Mutex<Option<Verdict>>,
    /// The cut-out may have lost a part that the figure lacks.
    is_unsure: AtomicBool,
    /// How far the camera is turned about its line of sight, in degrees.
    roll: Mutex<f32>,
    /// How far it looks down.
    tilt: Mutex<f32>,
    /// Cut-outs and focal lengths of the photos that the last figure was compared with.
    compared: Mutex<Vec<(GrayImage, Option<f32>)>>,
    /// From which side it looks, in degrees.
    side: Mutex<f32>,
}

impl Workshop for Arc<QuickWorkshop> {
    fn make(
        &self,
        model: &Arc<Mesh>,
        recipe: &Recipe,
        begins: &dyn Fn(Step) -> bool,
    ) -> Result<Figure, FigureError> {
        assert_eq!(model.triangles.len(), 12);
        lock(&self.begun).push(recipe.height_mm);
        while self.is_slow.load(SeqCst) && begins(Step::Close) {
            sleep(Duration::from_millis(1));
        }
        if !begins(Step::Close) {
            return Err(FigureError::Stopped);
        }
        let size = model.bounds().unwrap().size() / 30.0 * recipe.height_mm;
        if size.x > 500.0 {
            let highest_mm = 500.0 / size.x * recipe.height_mm;
            return Err(FigureError::TooLong { height_mm: recipe.height_mm, length_mm: size.x, highest_mm });
        }
        match recipe.base.name.as_str() {
            "endless" => loop {
                sleep(Duration::from_millis(1));
            },
            "impossible" => return Err(FigureError::NoRoomForName),
            "sponge" => return Err(FigureError::Model("it is as full of holes as a sponge".into())),
            "panic" => panic!("a fault in the workshop"),
            _ => {}
        }
        if recipe.base.move_mm[0] > 50.0 {
            return Err(FigureError::OffBase);
        }
        lock(&self.made).push(recipe.height_mm);
        Ok(block(model, recipe))
    }

    fn what_if(
        &self,
        model: &Arc<Mesh>,
        now: &Recipe,
        recipe: &Recipe,
    ) -> Option<Result<Trial, FigureError>> {
        if now.height_mm != recipe.height_mm {
            return None;
        }
        let trial = || {
            let Figure { stand, standing, .. } = self.make(model, recipe, &|_| true)?;
            let findings = of_standing(recipe).into_iter().map(|finding| finding.kind).collect();
            Ok(Trial { stand, standing, findings })
        };
        Some(recipe.check().and_then(|()| trial()))
    }

    fn compare(
        &self,
        _subject: &Mesh,
        photos: &[PhotoOutline],
        _stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Comparison, CompareError> {
        if let Some(index) = photos.iter().position(|photo| photo.mask.iter().all(|share| *share < 128)) {
            return Err(CompareError::NoSubject(index));
        }
        *lock(&self.compared) = photos.iter().map(|photo| (photo.mask.clone(), photo.focal_35mm)).collect();
        let verdict = lock(&self.verdict).unwrap_or(Verdict::Matches);
        let lacks = Difference {
            kind: Kind::Missing,
            size: 3.1,
            in_photo: Vec2::splat(20.0),
            on_figure: vec3(10.0, 0.0, 60.0),
            is_sure: true,
        };
        let differences = match verdict {
            Verdict::Differs => vec![lacks],
            Verdict::Matches if self.is_unsure.load(SeqCst) => vec![Difference { is_sure: false, ..lacks }],
            _ => Vec::new(),
        };
        let camera = Camera {
            from_world: Affine3A::from_translation(vec3(0.0, 0.0, -300.0))
                * Affine3A::from_rotation_z(lock(&self.roll).to_radians())
                * Affine3A::from_rotation_x((*lock(&self.tilt) - 90.0).to_radians())
                * Affine3A::from_rotation_z(-lock(&self.side).to_radians()),
            focal: 250.0,
            center: Vec2::splat(40.0),
        };
        let result = PhotoResult { verdict, camera, differences, error: 0.8 };
        // Each photo is measured better than the one before.
        let results =
            (0..photos.len()).map(|i| PhotoResult { error: 0.8 - 0.2 * i as f32, ..result.clone() });
        Ok(Comparison { photos: results.collect(), depth_checked: false })
    }
}

fn block(model: &Mesh, recipe: &Recipe) -> Figure {
    let width = model.bounds().unwrap().max.x;
    let height = recipe.height_mm;
    let base_top = if recipe.base.shape == BaseShape::None { 0.0 } else { recipe.base.height_mm };
    let subject = cuboid(vec3(-15.0, -8.0, 0.0), vec3(15.0, 8.0, height));
    let from_model = Affine3A::from_quat(Quat::from_rotation_arc(recipe.placement.up.direction(), Vec3::Z));
    let stand = Stand { from_model, ..upright(height, recipe.placement.turn, Vec3::Z * base_top) };
    let mut finished = subject.clone();
    finished.transform(stand.way());
    let mut pieces = vec![Piece::Figure; finished.triangles.len()];
    finished.append(&cuboid(vec3(-20.0, -12.0, 0.0), vec3(20.0, 12.0, base_top)));
    pieces.resize(finished.triangles.len(), Piece::Base);
    if !recipe.base.name.is_empty() {
        finished.append(&cuboid(vec3(-10.0, -12.0, base_top), vec3(10.0, -9.0, base_top + 0.8)));
        pieces.resize(finished.triangles.len(), Piece::Name);
    }
    let problem = |kind, severity, at| {
        let below_mm = if let FindingKind::ThinPart { wanted, .. } = kind { Some(wanted) } else { None };
        let suggestion =
            Some(Cure::Repair(Repair::Thicken { at: stand.spot(at), radius: 0.1, by_mm: 0.4, below_mm }));
        Finding { kind, severity, at, suggestion }
    };
    let leg = FindingKind::ThinLeg { diameter: 1.9, wanted: 2.5, height: 0.1 * height };
    let part = FindingKind::ThinPart { length: 5.0, volume: 3.0, wanted: 2.0 };
    let (at, top) = (vec3(10.0, 5.0, base_top + 0.1 * height), Vec3::Z * (base_top + height));
    let mut findings = match recipe.method {
        Method::PrintService => vec![
            problem(leg, Severity::Warning, at),
            problem(part.clone(), Severity::Warning, top),
            problem(part, Severity::Warning, top + Vec3::X),
        ],
        _ => vec![problem(leg, Severity::Fails, at)],
    };
    let thickened = recipe.repairs.iter().filter(|repair| matches!(repair, Repair::Thicken { .. })).count();
    findings.drain(..thickened.min(findings.len()));
    findings.splice(0..0, of_standing(recipe));
    if recipe.base.name == "hidden" {
        findings.truncate(1);
    }
    if recipe.base.name == "hopeless" {
        findings.iter_mut().for_each(|finding| finding.suggestion = None);
    }
    if recipe.base.name == "toppling" {
        let kind = FindingKind::Topples { degrees: 0.0 };
        findings = vec![Finding { kind, severity: Severity::Fails, at: top, suggestion: None }];
    }
    let report = PrintReport {
        passed: findings.iter().all(|finding| finding.severity == Severity::Warning),
        method: recipe.method,
        findings,
        size: vec3(20.0 + width, 24.0, base_top + height),
        volume: 1000.0,
        thinnest_leg: Some((if thickened > 0 { 2.7 } else { 1.9 }, at)),
        accuracy: 0.2,
    };
    let mut notes = vec![Note::MadeUp { share: 0.113, at: stand.spot(top) }];
    if recipe.base.name == "leaning" && recipe.placement.level {
        notes.push(Note::NotLevelled { degrees: 86.3 });
    }
    if recipe.base.name == "raised" {
        notes.push(Note::RaisedFoot { at: stand.spot(top), above: 2.2 });
    }
    let has_effect = |repair: &Repair| match repair {
        Repair::Remove { at } => at.z > 0.5 && height <= 100.0,
        _ => true,
    };
    let without_effect = (0..recipe.repairs.len()).filter(|&index| !has_effect(&recipe.repairs[index]));
    notes.extend(without_effect.map(|index| Note::RepairWithoutEffect { index }));
    let is_coloured = !model.colors.is_empty();
    Figure {
        finished,
        pieces,
        subject,
        base_top,
        is_coloured,
        stand,
        standing: standing(recipe),
        notes,
        report,
    }
}

/// Feet, base and name of [`block`]. A figure that somebody has tipped lifts a foot. A base that somebody has moved by more
/// than 10 mm doesn't reach under another one, and one moved by more than 50 mm under none. Letters stand at the front rim or
/// where somebody has put them, and reach over the edge if they are farther than 12 mm from the middle of the base.
fn standing(recipe: &Recipe) -> Standing {
    let Recipe { placement, base, .. } = recipe;
    let top = if base.shape == BaseShape::None { 0.0 } else { base.height_mm };
    let foot = |x: f32, state, gap: f32, over| StandingFoot {
        at: vec3(x, 0.0, top - 1.0 + gap),
        gap,
        state,
        over,
        longer: 0.0,
    };
    let lifted = match placement.is_automatic() {
        true => foot(10.0, FootState::Stands, 0.0, 0.0),
        false => foot(10.0, FootState::Hangs, 4.5, 0.0),
    };
    let over = (base.move_mm[0].abs() - 10.0).max(0.0);
    let plan = BasePlan {
        length: base.length_mm.unwrap_or(40.0),
        width: base.width_mm.unwrap_or(24.0),
        thickness: top,
        middle: base.move_mm.into(),
        rim: [[-20.0, -12.0], [20.0, -12.0], [20.0, 12.0], [-20.0, 12.0]].map(Vec2::from).to_vec(),
    };
    let at = base.name_at_mm.unwrap_or([0.0, -8.0]);
    let name = NamePlan {
        letter: base.letter_mm.unwrap_or(6.0),
        smallest: 3.0,
        length: 20.0,
        relief: base.relief_mm.unwrap_or(0.8),
        turn: base.name_turn.unwrap_or(0.0),
        at: at.into(),
        corners: [[-10.0, -11.0], [10.0, -11.0], [10.0, -5.0], [-10.0, -5.0]].map(Vec2::from),
        over: (Vec2::from(at).length() - 12.0).max(0.0),
        is_covered: false,
    };
    Standing {
        feet: vec![foot(-10.0, FootState::Stands, 0.0, over), lifted],
        is_flat: false,
        tipped_degrees: 0.0,
        base: (base.shape != BaseShape::None).then_some(plan),
        name: (!base.name.is_empty()).then_some(name),
    }
}

/// What is wrong with [`standing`].
fn of_standing(recipe: &Recipe) -> Vec<Finding> {
    let standing = standing(recipe);
    let fails = |kind, at, part| {
        let suggestion = Some(Cure::Fit(part));
        Finding { kind, severity: Severity::Fails, at, suggestion }
    };
    let mut findings = Vec::new();
    for foot in &standing.feet {
        if foot.state == FootState::Hangs {
            findings.push(fails(FindingKind::FootHangs { feet: 1, gap: foot.gap }, foot.at, Part::Stand));
        }
        if foot.over > 0.0 {
            findings.push(fails(FindingKind::BesideBase { feet: 1, over: foot.over }, foot.at, Part::Base));
        }
    }
    if let Some(name) = standing.name.filter(|name| name.over > 0.0) {
        findings.push(fails(FindingKind::NameOverEdge { over: name.over }, name.at.extend(4.0), Part::Name));
    }
    findings
}

/// How a figure stands that was neither tipped nor changed.
pub(crate) fn upright(height_mm: f32, turn: f32, shift: Vec3) -> Stand {
    let (tip, legs, from_model) = (Quat::IDENTITY, Vec::new(), Affine3A::IDENTITY);
    Stand { height_mm, turn, tip, legs, shift, from_model }
}

pub(crate) fn cuboid(min: Vec3, max: Vec3) -> Mesh {
    let corner = |i: u32| min + (max - min) * vec3((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32);
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let triangles = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
    Mesh::new((0..8).map(corner).collect(), triangles)
}

/// Overwrites a project's file, as a crash or a person with an editor could do.
fn spoil(lab: &Lab, id: &str, text: &str) {
    fs::write(lab.file(id, "project.json"), text).unwrap();
}
