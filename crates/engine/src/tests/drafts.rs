//! From a photo to a 3D model, with a shell script in place of the helper. It answers at once.

use std::{collections::BTreeSet, os::unix::fs::PermissionsExt, path::Path, sync::OnceLock};

use miniaturist_generate::files::ModelFile;

use super::{served::serve, *};
use crate::{drafts::read_shape, project::Project};

/// What the script looks for beside itself: `slow` keeps it busy, `trouble` holds what it says instead of a result, and
/// `crash` ends it without a word. It notes every request in `requests`.
const HELPER: &str = r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
read -r request
echo "$request" >> requests
into=$(echo "$request" | sed -n 's/.*"into":"\([^"]*\)".*/\1/p')
echo '"begins"'
echo '{"did":{"done":0,"of":4}}'
echo '{"did":{"done":1,"of":4}}'
while [ -e slow ]; do sleep 0.01; done
[ -e crash ] && exit 7
if [ -e trouble ]; then cat trouble; exit; fi
case "$request" in
  *'"load"'*) mkdir -p model && for name in network palette; do
    case "$request" in *"\"$name\""*) printf abc > "model/$name" ;; esac
  done ;;
  *'"colour"'*) mkdir -p "$into" && cp coloured.ply "$into/model.ply" ;;
  *'"finish"'*) mkdir -p "$into" && cp shape.ply "$into/model.ply" && printf origin > "$into/model.origin" ;;
  *) mkdir -p "$into" && cp shape.ply "$into/model.ply" && printf '{}' > "$into/draft.json" ;;
esac
echo '"finished"'
"#;

/// An AI model that is there, with its stand-in.
pub(super) fn quick_ai(folder: &Path) -> Ai {
    let folder = folder.join("ai");
    fs::create_dir_all(folder.join("model")).unwrap();
    for name in ["network", "palette"] {
        fs::write(folder.join("model").join(name), "abc").unwrap();
    }
    let shape = cuboid(Vec3::ZERO, vec3(20.0, 10.0, 30.0));
    files::write_ply(&shape, File::create(folder.join("shape.ply")).unwrap()).unwrap();
    let program = folder.join("helper.sh");
    fs::write(&program, HELPER).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let part = |name| vec![ModelFile { name, url: "", size: 3, sha256: "" }];
    Ai {
        files: part("network"),
        colour_files: part("palette"),
        lock: folder.join("lock"),
        memory: OnceLock::from(12_000_000_000),
        folder: folder.join("model"),
        program,
    }
}

impl Lab {
    /// A project with nothing but a photo. Returns its id.
    pub(super) fn photo_project(&self) -> String {
        let answer = self.succeed("create_project", json!({"name": "Luna", "files": [self.cut_out()]}));
        assert_eq!(answer.data["next"], json!([{"next": "make_drafts"}]));
        assert!(answer.text.contains("make_drafts"), "{}", answer.text);
        answer.data["project"].as_str().unwrap().into()
    }

    pub(super) fn helper_file(&self, name: &str) -> PathBuf {
        self.folder.path().join("ai").join(name)
    }

    pub(super) fn tell_helper(&self, name: &str, text: &str) {
        fs::write(self.helper_file(name), text).unwrap();
    }

    pub(super) fn let_helper(&self, name: &str) {
        fs::remove_file(self.helper_file(name)).unwrap();
    }

    /// What the helpers had to do: "load", "draft", "finish" or "colour".
    pub(super) fn tasks(&self) -> Vec<String> {
        let text = fs::read_to_string(self.helper_file("requests")).unwrap_or_default();
        let task = |line| match &serde_json::from_str::<Value>(line).unwrap()["task"] {
            Value::String(task) => task.clone(),
            task => task.as_object().unwrap().keys().next().unwrap().clone(),
        };
        text.lines().map(task).collect()
    }

    fn numbers(&self, id: &str) -> Vec<u64> {
        let data = self.succeed("get_project", json!({"project": id})).data;
        data["drafts"].as_array().unwrap().iter().map(|it| it["number"].as_u64().unwrap()).collect()
    }

    /// Whether there is a folder for unfinished files.
    pub(super) fn is_at_work(&self) -> bool {
        let mut entries = fs::read_dir(self.engine.home()).unwrap().flatten();
        entries.any(|entry| entry.file_name().to_string_lossy().starts_with(".incomplete"))
    }

    /// Why an operation didn't do what was asked, as a code.
    pub(super) fn why(&self, name: &str, input: Value) -> String {
        let answer = self.run(name, input);
        assert!(answer.failed, "{answer:?}");
        answer.data["refusal"].as_str().unwrap().into()
    }

    pub(super) fn load(&self, id: &str) -> Project {
        self.engine.load(id).unwrap()
    }
}

#[test]
fn a_photo_becomes_a_figure() {
    let lab = Lab::new();
    let id = lab.photo_project();
    let answer = lab.succeed("make_drafts", json!({"project": id}));
    assert_eq!(
        answer.text,
        "luna has 3 drafts from photo-1: 1, 2, 3.\nNext: look at the drafts (make_drafts shows them), compare the pose \
         with the photo and count legs, ears and tails, from behind too. Face and fur only come in the next step. Then finish the best one \
         (finish_draft). If none fits, make_drafts(more=true) makes 3 more."
    );
    let names: Vec<_> = answer.pictures.iter().map(|picture| &*picture.name).collect();
    assert_eq!(names, ["draft 1", "draft 2", "draft 3"]);
    assert!(answer.pictures.iter().all(|picture| picture.file.is_file()));
    assert_eq!(answer.data["next"], json!([{"next": "choose_draft"}]));
    let project = lab.succeed("get_project", json!({"project": id}));
    assert_eq!(project.data["drafts"], answer.data["drafts"]);
    assert_eq!(project.data["next"], json!([{"next": "choose_draft"}]));
    assert!(project.text.contains("finish_draft"), "{}", project.text);
    assert_eq!(lab.load(&id).history.len(), 2, "drafts change nothing in the project");
    let list = lab.succeed("list_projects", json!({}));
    assert!(list.text.ends_with("No 3D model yet. Drafts to choose from: 3."), "{}", list.text);
    assert_eq!(list.data["projects"][0]["drafts"], 3);

    // They are only made once.
    lab.succeed("make_drafts", json!({"project": id}));
    assert_eq!(lab.tasks(), ["draft"; 3]);
    lab.succeed("make_drafts", json!({"project": id, "more": true}));
    assert_eq!(lab.numbers(&id), [1, 2, 3, 4, 5, 6]);

    let answer = lab.succeed("finish_draft", json!({"project": id, "draft": "5"}));
    assert!(answer.text.starts_with("Done: made the 3D model from draft 5 of photo-1."), "{}", answer.text);
    assert!(answer.text.contains("Print check"), "{}", answer.text);
    let project = lab.load(&id);
    let model = project.model().unwrap();
    assert_eq!((&*model.id, &*model.original), ("model-1", "luna.png"));
    assert_eq!(model.made_from.as_ref().unwrap().draft, 5);
    assert_eq!(fs::read(lab.file(&id, "models").join(model.origin_file())).unwrap(), b"origin");
    assert_eq!(project.history.len(), 3, "one step in the history");
    let facts = lab.succeed("get_project", json!({"project": id}));
    let model = json!({"id": "model-1", "original": "luna.png", "draft": 5, "in_use": true});
    assert_eq!(facts.data["models"], json!([model]));
    assert!(facts.text.contains("model-1 (made from draft 5 of photo-1, in use)"), "{}", facts.text);

    let finished: Vec<_> = (0..6).map(|i| &facts.data["drafts"][i]["model"]).collect();
    assert_eq!(json!(finished), json!([null, null, null, null, "model-1", null]));

    // Another choice, and then the first one again: that is there already.
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    lab.succeed("finish_draft", json!({"project": id, "draft": "5"}));
    let project = lab.load(&id);
    assert_eq!((project.models.len(), &*project.model().unwrap().id), (2, "model-1"));
    assert_eq!(lab.tasks().iter().filter(|task| *task == "finish").count(), 2);
    lab.succeed("undo", json!({"project": id, "steps": 3}));
    assert!(lab.load(&id).model().is_none());
    assert_eq!(lab.numbers(&id).len(), 6);
    assert!(!lab.is_at_work(), "nothing is left behind");
}

#[test]
fn a_new_outline_has_its_own_drafts() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.succeed("make_drafts", json!({"project": id}));
    let other = lab.picture(80, "other.png", |x, _| if x < 40 { 255 } else { 0 });
    lab.succeed("cut_out", json!({"project": id, "photo": "photo-1", "file": other}));
    assert!(lab.numbers(&id).is_empty());
    assert_eq!(lab.why("finish_draft", json!({"project": id, "draft": "1"})), "changed");
    lab.succeed("undo", json!({"project": id}));
    assert_eq!(lab.numbers(&id), [1, 2, 3]);
}

#[test]
fn whoever_waits_hears_how_far_it_is() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.tell_helper("slow", "");
    let agent = Caller::agent("Codex");
    let work = lab.run_for(&agent, "make_drafts", json!({"project": id}), Duration::ZERO).work.unwrap();
    until(|| lab.engine.works.now()[0].progress.is_some_and(|it| it.done == 1));
    let progress = json!({"done": 1, "of": 4, "draft": 1, "last_draft": 3, "seconds_left": null});
    let now = json!(lab.engine.works.now()[0]);
    assert_eq!((&now["doing"], &now["progress"]), (&json!("drafting"), &progress));
    let answer = lab.run_for(&agent, "wait", json!({"work": work}), Duration::ZERO);
    assert!(answer.text.contains("Still working: making draft 1 of 3, 25 % done."), "{}", answer.text);

    // The second one for the same project waits, and finds what the first has made.
    let second = lab.run_for(&agent, "make_drafts", json!({"project": id}), Duration::ZERO).work.unwrap();
    lab.let_helper("slow");
    for work in [work, second] {
        let answer = lab.succeed("wait", json!({"work": work}));
        assert_eq!(answer.data["drafts"].as_array().unwrap().len(), 3);
    }
    assert_eq!(lab.tasks().len(), 3);

    // From now on, it knows how long one takes.
    let pace = lab.engine.ai_model();
    assert!(pace.draft_seconds.is_some() && pace.finish_seconds.is_none(), "{pace:?}");
    fs::write(lab.engine.home().join(".engine-pace.json"), r#"{"drafts":[90,100,200],"finished":[]}"#)
        .unwrap();
    lab.tell_helper("slow", "");
    let more = json!({"project": id, "more": true});
    let work = lab.run_for(&agent, "make_drafts", more, Duration::ZERO).work.unwrap();
    until(|| lab.engine.works.now()[0].progress.is_some());
    let answer = lab.run_for(&agent, "wait", json!({"work": &work}), Duration::ZERO);
    assert!(answer.text.contains("making draft 4 of 6, "), "{}", answer.text);
    assert!(answer.text.contains(" % done, about 5 more minutes."), "{}", answer.text);
    lab.succeed("cancel", json!({"work": work}));
    until(|| !lab.is_at_work());
}

#[test]
fn choosing_one_stops_the_others() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.succeed("make_drafts", json!({"project": id}));
    lab.tell_helper("slow", "");
    let more = json!({"project": id, "more": true});
    let work = lab.run_for(&Caller::Person, "make_drafts", more, Duration::ZERO).work.unwrap();
    until(|| lab.tasks().len() == 4);
    let finish = json!({"project": id, "draft": "2"});
    let finish = lab.run_for(&Caller::Person, "finish_draft", finish, Duration::ZERO).work.unwrap();
    let stopped = lab.run("wait", json!({"work": work}));
    assert_eq!(stopped.text, "Draft 2 was chosen, so no more are needed.");
    assert_eq!(stopped.data["refusal"], "stopped");
    lab.let_helper("slow");
    lab.succeed("wait", json!({"work": finish}));
    assert_eq!(lab.load(&id).model().unwrap().made_from.as_ref().unwrap().draft, 2);
    assert_eq!(lab.numbers(&id), [1, 2, 3]);
}

#[test]
fn stopping_ends_the_helper_and_keeps_the_drafts() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.succeed("make_drafts", json!({"project": id}));
    lab.tell_helper("slow", "");
    let more = json!({"project": id, "more": true});
    let work = lab.run_for(&Caller::Person, "make_drafts", more, Duration::ZERO).work.unwrap();
    until(|| lab.tasks().len() == 4);
    lab.succeed("cancel", json!({"work": work}));
    // Its folder goes only after it has ended.
    until(|| !lab.is_at_work());
    lab.let_helper("slow");
    assert_eq!(lab.numbers(&id), [1, 2, 3]);

    // The outline changes meanwhile.
    lab.tell_helper("slow", "");
    let more = json!({"project": id, "more": true});
    let work = lab.run_for(&Caller::Person, "make_drafts", more, Duration::ZERO).work.unwrap();
    until(|| lab.tasks().len() == 5);
    let other = lab.picture(80, "other.png", |x, _| if x < 40 { 255 } else { 0 });
    lab.succeed("cut_out", json!({"project": id, "photo": "photo-1", "file": other}));
    let answer = lab.run("wait", json!({"work": work}));
    assert_eq!(answer.data["refusal"], "changed");
    assert!(answer.text.starts_with("The outline was changed meanwhile"), "{}", answer.text);
}

#[test]
fn what_goes_wrong_is_told() {
    let lab = Lab::new();
    let id = lab.photo_project();
    let input = json!({"project": id});
    let trouble = |kind: &str, text: &str| {
        lab.tell_helper("trouble", &json!({"failed": {"kind": kind, "text": text}}).to_string());
        let answer = lab.run("make_drafts", input.clone());
        (answer.data["refusal"].as_str().unwrap().to_owned(), answer.text)
    };
    let (why, text) = trouble("photo_refused", "the photo seems to show nudity");
    assert_eq!((&*why, &*text), ("photo_refused", "The photo seems to show nudity."));
    assert_eq!(trouble("no_shape", "nothing").0, "no_shape");
    assert_eq!(trouble("no_subject", "nothing").0, "no_subject");
    lab.let_helper("trouble");
    lab.tell_helper("crash", "");
    let text = lab.refuse("make_drafts", input.clone());
    assert_eq!(text, "The helper process failed: exit status: 7. Try again.");
    lab.let_helper("crash");
    lab.succeed("make_drafts", input);

    let empty = lab.succeed("create_project", json!({"name": "Empty"})).data["project"].clone();
    assert!(lab.refuse("make_drafts", json!({"project": empty})).starts_with("There is no photo yet."));
    let more = [lab.cut_out_of(80, "a.png"), lab.cut_out_of(96, "b.png")];
    lab.succeed("add_files", json!({"project": empty, "files": more}));
    let text = lab.refuse("make_drafts", json!({"project": empty}));
    assert!(text.ends_with("best: photo-1, photo-2."), "{text}");
    assert!(lab.refuse("make_drafts", json!({"project": empty, "photo": "photo-7"})).contains("no photo"));
    let answer = lab.succeed("make_drafts", json!({"project": empty, "photo": "photo-2"}));
    assert_eq!(answer.data["drafts"][0]["photo"], "photo-2");
}

#[test]
fn a_person_agrees_before_the_ai_model_is_loaded() {
    let lab = Lab::new();
    lab.engine.address.set("http://127.0.0.1:4747".into()).unwrap();
    let id = lab.photo_project();
    fs::remove_file(lab.helper_file("model/network")).unwrap();
    assert_eq!(lab.engine.ai_model().to_load_bytes, 3);
    let (input, agent) = (json!({"project": id}), Caller::agent("Codex"));
    let answer = lab.run_for(&agent, "make_drafts", input.clone(), PATIENCE);
    let work = answer.work.unwrap();
    assert!(answer.text.contains("It includes DINOv3 by Meta."), "{}", answer.text);
    assert!(answer.text.contains("Only a person may decide this"), "{}", answer.text);
    assert_eq!(json!(lab.engine.works.now()[0])["asks"]["load_bytes"], 3);
    assert!(lab.tasks().is_empty());
    assert!(lab.engine.works.click(&work, false));
    let refused = lab.run_for(&agent, "wait", json!({"work": work}), PATIENCE);
    assert!(refused.failed && lab.tasks().is_empty(), "{refused:?}");

    let work = lab.run_for(&agent, "make_drafts", input.clone(), PATIENCE).work.unwrap();
    assert!(lab.engine.works.click(&work, true));
    assert!(!lab.run_for(&agent, "wait", json!({"work": work}), PATIENCE).failed);
    assert_eq!(lab.tasks(), ["load", "draft", "draft", "draft"]);

    // A person has seen the licence before they called it, and full control needs nobody.
    fs::remove_file(lab.helper_file("model/network")).unwrap();
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    assert_eq!(lab.tasks()[4..], ["load", "finish"]);
    fs::remove_file(lab.helper_file("model/network")).unwrap();
    lab.engine.set_full_control(true).unwrap();
    let answer = lab.run_for(&agent, "finish_draft", json!({"project": id, "draft": "2"}), PATIENCE);
    assert!(!answer.failed && answer.work.is_none(), "{answer:?}");
}

#[test]
fn a_computer_that_cant_do_it_says_so_before_the_download() {
    let lab = Lab::with(Times::default(), |ai| {
        ai.memory = OnceLock::from(5_700_000_000);
        ai.folder = "/nowhere".into();
    });
    let answer = lab.succeed("create_project", json!({"name": "Luna", "files": [lab.cut_out()]}));
    assert_eq!(answer.data["next"], json!([{"next": "add_model"}]));
    let refused = lab.run("make_drafts", json!({"project": "luna"}));
    assert_eq!(refused.data["refusal"], "not_this_computer");
    assert!(refused.text.contains("may use 5.7 GB, but 7.0 GB are needed"), "{}", refused.text);

    let lab = Lab::with(Times::default(), |ai| ai.files[0].size = 1 << 60);
    let id = lab.photo_project();
    assert_eq!(lab.why("make_drafts", json!({"project": id})), "no_space");
    assert!(lab.tasks().is_empty());
}

/// The drafts as a version of the app before [`crate::drafts`] kept the version of their generator.
fn make_older(lab: &Lab, id: &str) {
    for draft in lab.engine.drafts(id, &lab.load(id)).unwrap().facts(&lab.load(id)) {
        fs::remove_file(lab.engine.draft_folder(id, &draft.id).unwrap().join("version")).unwrap();
    }
}

#[test]
fn older_drafts_stay_and_new_ones_know_their_generator() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.succeed("make_drafts", json!({"project": id}));
    make_older(&lab, &id);
    let version = |lab: &Lab| lab.load(&id).model().unwrap().made_from.as_ref().unwrap().version;
    lab.succeed("finish_draft", json!({"project": id, "draft": "2"}));
    assert_eq!(version(&lab), 1);

    // The names of the folders are the same as in version 1 of the generator.
    let project = lab.load(&id);
    let (photo, cut_out) = project.cut_out_photos().next().unwrap();
    let name = crate::disk::fingerprint(format!("{:?}", (1, &photo.file, cut_out)));
    let answer = lab.succeed("make_drafts", json!({"project": id, "more": true}));
    assert_eq!(answer.data["drafts"][0]["id"], format!("{name}-1"));
    let models =
        |data: &Value| -> Vec<Value> { (0..6).map(|i| data["drafts"][i]["model"].clone()).collect() };
    assert_eq!(json!(models(&answer.data)), json!([null, "model-1", null, null, null, null]));
    lab.succeed("finish_draft", json!({"project": id, "draft": "5"}));
    assert_eq!(version(&lab), miniaturist_generate::VERSION);

    // Made again by the newer generator, the second draft is another one.
    fs::remove_dir_all(lab.file(&id, "cache")).unwrap();
    let answer = lab.succeed("make_drafts", json!({"project": id, "more": true}));
    assert_eq!(answer.data["drafts"][1]["number"], 2);
    assert_eq!(answer.data["drafts"][1]["model"], json!(null));
    lab.succeed("finish_draft", json!({"project": id, "draft": "2"}));
    assert_eq!(lab.load(&id).models.len(), 3);
}

#[test]
fn a_large_loose_piece_is_told() {
    let lab = Lab::new();
    let id = lab.photo_project();
    let body = cuboid(Vec3::ZERO, vec3(20.0, 10.0, 30.0));
    // The surface of the body is 2200 mm². A cube with sides of 2.7 mm has 2 % of it, one with 1.35 mm has 0.5 %.
    let with_cube = |side: f32| {
        let mut shape = body.clone();
        shape.append(&cuboid(Vec3::splat(40.0), Vec3::splat(40.0 + side)));
        files::write_ply(&shape, File::create(lab.helper_file("shape.ply")).unwrap()).unwrap();
    };
    with_cube(1.35);
    let answer = lab.succeed("make_drafts", json!({"project": id}));
    assert!(!answer.text.contains("loose"), "{}", answer.text);
    assert!(answer.data["drafts"][0].get("loose_percent").is_none());
    with_cube(2.708);
    let answer = lab.succeed("make_drafts", json!({"project": id, "more": true}));
    let told = "\nA large piece of draft 4 is loose (2 % of its surface). The figure would leave it out.\n";
    assert!(answer.text.contains(told) && !answer.text.contains("draft 3 is"), "{}", answer.text);
    assert_eq!(answer.data["drafts"][3]["loose_percent"], 2.0);
    // Older drafts say nothing.
    fs::remove_file(
        lab.engine
            .draft_folder(&id, answer.data["drafts"][3]["id"].as_str().unwrap())
            .unwrap()
            .join("loose.json"),
    )
    .unwrap();
    let project = lab.succeed("get_project", json!({"project": id}));
    assert!(project.data["drafts"][3].get("loose_percent").is_none());
}

#[test]
fn the_browser_gets_pictures_and_shapes_of_drafts() {
    let lab = Lab::new();
    let id = lab.photo_project();
    let drafts = lab.succeed("make_drafts", json!({"project": id})).data["drafts"].clone();
    let ids: BTreeSet<_> = drafts.as_array().unwrap().iter().map(|it| it["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 3);
    let served = serve(lab);
    let get =
        |name: &str, what: &str| served.ask(&format!("GET /api/projects/{id}/drafts/{name}/{what}"), b"");
    let first = drafts[0]["id"].as_str().unwrap();
    let picture = get(first, "picture");
    assert_eq!((picture.status, &picture.body[1..4]), (200, b"PNG".as_slice()));
    let model = get(first, "model");
    assert_eq!((model.status, &model.body[4..8]), (200, 12_u32.to_le_bytes().as_slice()));
    for wrong in ["1", "..", "x-1"] {
        assert_eq!(get(wrong, "model").status, 404, "{wrong}");
    }
}

#[test]
fn drafts_stand_like_the_figure() {
    let folder = tempfile::tempdir().unwrap();
    let mut shape = cuboid(Vec3::ZERO, vec3(30.0, 10.0, 20.0));
    shape.append(&cuboid(vec3(20.0, 0.0, 20.0), vec3(30.0, 10.0, 40.0)));
    shape.transform(Affine3A::from_rotation_z(2.0));
    files::write_ply(&shape, File::create(folder.path().join("model.ply")).unwrap()).unwrap();
    let shown = read_shape(folder.path()).unwrap();
    let highest = shown.positions.iter().max_by(|a, b| a.z.total_cmp(&b.z)).unwrap();
    assert!(highest.x > 0.1 && (highest.z - 1.0).abs() < 1e-3, "the head is at {highest}");
}

/// How the figure of a project is turned, and how many repairs it has.
fn turn_and_repairs(project: &Project) -> (f32, usize) {
    let recipe = &project.state().recipe;
    (recipe.placement.turn, recipe.repairs.len())
}

#[test]
fn the_side_in_the_photo_comes_to_the_front() {
    let lab = Lab::new();
    *lock(&lab.workshop.side) = 100.0;
    let id = lab.photo_project();
    let drafts = lab.succeed("make_drafts", json!({"project": id})).data["drafts"].clone();
    let folder = lab.engine.draft_folder(&id, drafts[0]["id"].as_str().unwrap()).unwrap();
    // Seen from 100 degrees, the end at +x is in front.
    let shape = read_shape(&folder).unwrap();
    let front = shape.positions.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    assert!(front.y < -0.33 && shape.bounds().unwrap().size().y > 0.6, "{front}");

    let answer = lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    assert_eq!(turn_and_repairs(&lab.load(&id)).0, -90.0);
    assert_eq!(lab.load(&id).history.len(), 3, "one step in the history");
    assert_eq!(answer.data["project"], json!(id));

    // A photo from above has no such side. Then a turn that is there stays.
    *lock(&lab.workshop.tilt) = 80.0;
    lab.succeed("make_drafts", json!({"project": id, "more": true}));
    lab.succeed("change_settings", json!({"project": id, "turn": 180}));
    lab.succeed("finish_draft", json!({"project": id, "draft": "4"}));
    assert_eq!(turn_and_repairs(&lab.load(&id)).0, 180.0);
    // Each model remembers its own.
    let back = json!({"project": id, "model": "model-1", "height_mm": 80});
    let answer = lab.succeed("change_settings", back);
    assert!(
        answer.text.starts_with("Done: switched to model-1, set the height to 80 mm."),
        "{}",
        answer.text
    );
    assert_eq!(turn_and_repairs(&lab.load(&id)).0, -90.0);
}

#[test]
fn another_model_starts_without_the_repairs() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.succeed("make_drafts", json!({"project": id}));
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    lab.succeed("set_base", json!({"project": id, "name": "Luna"}));
    let repair = || lab.succeed("repair", json!({"project": id, "action": "fix"}));
    repair();
    assert_eq!(turn_and_repairs(&lab.load(&id)).1, 1);

    let answer = lab.succeed("finish_draft", json!({"project": id, "draft": "2"}));
    let done = "Done: made the 3D model from draft 2 of photo-1, without the repairs of the one before.";
    assert!(answer.text.starts_with(done), "{}", answer.text);
    let project = lab.load(&id);
    assert_eq!((turn_and_repairs(&project).1, &*project.state().recipe.base.name), (0, "Luna"));
    lab.succeed("undo", json!({"project": id}));
    let project = lab.load(&id);
    assert_eq!((turn_and_repairs(&project).1, &*project.model().unwrap().id), (1, "model-1"));

    // The same for a finished one, whoever chooses it, and for one from elsewhere.
    for (name, input) in [
        ("finish_draft", json!({"project": id, "draft": "2"})),
        ("change_settings", json!({"project": id, "model": "model-1"})),
        ("add_files", json!({"project": id, "files": [lab.model()]})),
    ] {
        if turn_and_repairs(&lab.load(&id)).1 == 0 {
            repair();
        }
        let answer = lab.succeed(name, input);
        assert!(answer.text.contains("without the repairs of the one before."), "{}", answer.text);
        assert_eq!(turn_and_repairs(&lab.load(&id)).1, 0, "{name}");
    }
}

#[test]
fn nobody_finishes_the_draft_of_another_photo() {
    let lab = Lab::new();
    let files = [lab.cut_out_of(80, "a.png"), lab.cut_out_of(96, "b.png")];
    lab.succeed("create_project", json!({"name": "Luna", "files": files}));
    let ids = ["photo-1", "photo-2"].map(|photo| {
        let made = lab.succeed("make_drafts", json!({"project": "luna", "photo": photo}));
        made.data["drafts"][1]["id"].as_str().unwrap().to_owned()
    });
    let text = lab.refuse("finish_draft", json!({"project": "luna", "draft": "2"}));
    let both = format!("{} from photo-1, {} from photo-2.", ids[0], ids[1]);
    assert!(text.starts_with("Several photos have a draft 2.") && text.ends_with(&both), "{text}");

    // Those of photo-2 are the last ones that somebody has asked for.
    let answer = lab.succeed("finish_draft", json!({"project": "luna", "draft": ids[0]}));
    assert!(answer.text.starts_with("Done: made the 3D model from draft 2 of photo-1."), "{}", answer.text);
    assert_eq!(lab.load("luna").model().unwrap().made_from.as_ref().unwrap().photo, "photo-1");
    let facts = lab.succeed("get_project", json!({"project": "luna"})).data;
    assert_eq!(facts["drafts"][0]["photo"], "photo-1", "the browser shows the same");

    let other = lab.picture(80, "other.png", |x, _| if x < 40 { 255 } else { 0 });
    lab.succeed("cut_out", json!({"project": "luna", "photo": "photo-1", "file": other}));
    assert_eq!(lab.why("finish_draft", json!({"project": "luna", "draft": ids[0]})), "changed");
}

#[test]
fn a_damaged_draft_is_made_again() {
    let lab = Lab::new();
    let id = lab.photo_project();
    let drafts = lab.succeed("make_drafts", json!({"project": id})).data["drafts"].clone();
    let folder = |i: usize| lab.engine.draft_folder(&id, drafts[i]["id"].as_str().unwrap()).unwrap();
    let (first, second) = (folder(0), folder(1));
    fs::write(first.join("draft.json"), "").unwrap();
    let text = lab.refuse("finish_draft", json!({"project": id, "draft": "1"}));
    assert_eq!(text, "The draft was damaged, so it was removed. make_drafts makes it again.");
    assert_eq!(lab.numbers(&id), [2, 3]);

    fs::remove_file(second.join("four-sides.png")).unwrap();
    fs::write(second.join("model.ply"), "ply").unwrap();
    assert_eq!(lab.succeed("make_drafts", json!({"project": id})).pictures.len(), 3);
    assert_eq!((lab.numbers(&id), lab.tasks().len()), (vec![1, 2, 3], 5));

    // The browser finds out first.
    fs::write(second.join("model.ply"), "ply").unwrap();
    assert!(lab.engine.draft_shape(&second).is_err());
    assert_eq!(lab.numbers(&id), [1, 3]);
}

#[test]
fn a_figure_that_doesnt_fit_its_own_photo_needs_another_draft() {
    let lab = Lab::new();
    let id = lab.photo_project();
    lab.succeed("make_drafts", json!({"project": id}));
    *lock(&lab.workshop.verdict) = Some(Verdict::NoFit);
    let codes = |answer: &Answer| {
        let next = answer.data["next"].as_array().unwrap().iter();
        next.map(|step| step["next"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    // Before the repairs, because another draft starts without them.
    let answer = lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    assert_eq!(codes(&answer), ["choose_another_draft", "fix"]);
    let last = answer.text.lines().last().unwrap();
    assert!(last.contains("its draft may have a fault. Then finish another one (finish_draft)"), "{last}");

    // With another outline, it isn't its own photo any more, and a model from elsewhere has none.
    let other = lab.picture(80, "other.png", |x, _| if x < 40 { 255 } else { 0 });
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    let answer = lab.succeed("cut_out", json!({"project": id, "photo": "photo-1", "file": other}));
    assert_eq!(codes(&answer), ["check_cut_out", "fix", "count_and_export"]);
    lab.succeed("undo", json!({"project": id}));
    let answer = lab.succeed("add_files", json!({"project": id, "files": [lab.model()]}));
    assert_eq!(codes(&answer)[0], "check_cut_out");
}
