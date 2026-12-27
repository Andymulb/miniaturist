//! What programs learn from an answer besides its sentences.

use super::*;
use crate::{
    facts::{self, Answers},
    finished::Photos,
};

/// The reason of a refusal, and the sentence for it.
fn refusal(answer: Answer) -> (Value, String) {
    assert!(answer.failed, "{answer:?}");
    let mut data = answer.data;
    data.as_object_mut().unwrap().remove("project");
    (data, answer.text)
}

#[test]
fn a_refusal_has_a_code_for_programs() {
    let lab = Lab::new();
    let id = lab.project();
    let plain = lab.folder.path().join("plain.png");
    image::RgbImage::from_pixel(80, 80, image::Rgb([200; 3])).save(&plain).unwrap();
    lab.succeed("add_files", json!({"project": id, "files": [plain]}));
    let notes = lab.folder.path().join("notes.txt");
    fs::write(&notes, "Luna likes fish").unwrap();
    let range = |name, from, to| json!({"refusal": "out_of_range", "name": name, "from": from, "to": to});
    let code = |name| json!({"refusal": name});
    for (name, input, expected) in [
        ("change_settings", json!({"height_mm": 700}), range("height_mm", 5.0, 300.0)),
        ("change_settings", json!({"height_mm": 5, "turn": 400}), range("turn", -360.0, 360.0)),
        // The base goes with the figure.
        ("set_base", json!({"height_mm": 1.4, "sink_mm": 1}), range("sink_mm", 0.3, 0.9)),
        ("repair", json!({"action": "thicken", "at": [0, 8, 40]}), range("radius_mm", 0.5, 35.0)),
        ("repair", json!({"action": "remove", "at": [0, 8, 20]}), code("no_effect")),
        ("repair", json!({"action": "fix", "problem": "thin-leg-1-0000"}), code("problem_gone")),
        ("cut_out", json!({"photo": "photo-2", "subjects": [1]}), code("no_subject")),
        (
            "add_files",
            json!({"files": [lab.cut_out(), &notes]}),
            json!({"refusal": "unreadable", "file": &notes}),
        ),
        (
            "set_base",
            json!({"name": "Ĳsbrand"}),
            json!({"refusal": "letter_missing", "letter": "Ĳ", "other_font": "sans"}),
        ),
        ("undo", json!({"redo": true}), code("other")),
        ("get_project", json!({"project": "bello"}), code("no_project")),
        // These two are saved all the same.
        ("set_base", json!({"name": "impossible"}), code("no_room_for_name")),
        ("set_base", json!({"name": "sponge"}), code("no_figure")),
    ] {
        let mut input = input;
        if input["project"].is_null() {
            input["project"] = id.clone().into();
        }
        let (data, text) = refusal(lab.run(name, input));
        assert_eq!(data, expected, "{text}");
    }
}

/// The project is there even if no figure comes out of it. A page that has just started it has to find it.
#[test]
fn work_that_failed_tells_its_project() {
    let lab = Lab::new();
    let long = json!({"name": "Luna", "files": [lab.model_of(800.0)]});
    let expected =
        json!({"project": "luna", "refusal": "too_long", "length_mm": 1866.667, "highest_mm": 18.75});
    let answer = lab.run("create_project", long);
    assert_eq!((answer.failed, answer.data), (true, expected), "{}", answer.text);

    lab.workshop.is_slow.store(true, SeqCst);
    let work =
        lab.begin("create_project", json!({"name": "Rex", "files": [lab.model()], "height_mm": 80}), 80.0);
    lab.succeed("cancel", json!({"work": work}));
    let stopped = lab.run("wait", json!({"work": work}));
    assert_eq!((stopped.failed, stopped.data), (true, json!({"project": "rex", "refusal": "stopped"})));
}

/// The codes of what makes sense next, and the sentence for it.
fn next(answer: &Answer) -> (Vec<&str>, &str) {
    let steps = answer.data["next"].as_array().unwrap_or_else(|| panic!("{answer:?}"));
    (steps.iter().map(|step| step["next"].as_str().unwrap()).collect(), answer.text.lines().last().unwrap())
}

#[test]
fn what_makes_repairs_useless_comes_before_them() {
    let fix = "Next: repair(action=\"fix\") carries out everything";
    let differs = "Next: look at the places where the outline differs (compare_with_photos).";
    let service = json!({"method": "print-service"});
    let none = json!({});
    for (verdict, settings, codes, sentence) in [
        (Verdict::Matches, &none, vec!["fix"], fix),
        (Verdict::Matches, &service, vec!["fix", "count_and_export"], fix),
        (Verdict::Differs, &none, vec!["look_at_differences", "fix"], differs),
        (Verdict::Differs, &service, vec!["look_at_differences", "fix", "count_and_export"], differs),
        (Verdict::NoFit, &none, vec!["fix"], fix),
        (
            Verdict::NoFit,
            &service,
            vec!["check_cut_out", "fix", "count_and_export"],
            "Next: check the cut-out (cut_out). If it is right and shows the whole subject, another model may fit \
             better. To go on without that: repair(action=\"fix\") carries out everything",
        ),
        (
            Verdict::SeveralPlaces,
            &service,
            vec!["add_photo", "fix", "count_and_export"],
            "Next: add a photo from another side (add_files). To go on without that: ",
        ),
    ] {
        let lab = Lab::new();
        *lock(&lab.workshop.verdict) = Some(verdict);
        // A guess never comes before something that was measured.
        lab.workshop.is_unsure.store(true, SeqCst);
        let mut settings = settings.clone();
        settings["project"] = lab.project().into();
        settings["height_mm"] = 71.into();
        let answer = lab.succeed("change_settings", settings.clone());
        let (told, last) = next(&answer);
        assert_eq!(told, codes, "{verdict:?} {settings}");
        assert!(last.starts_with(sentence), "{last}");
        // It doesn't depend on what somebody has asked.
        for name in ["get_project", "check_print", "compare_with_photos", "look"] {
            let other = lab.succeed(name, json!({"project": settings["project"]}));
            assert_eq!(next(&other), next(&answer), "{name}");
        }
    }
}

#[test]
fn only_the_first_step_matters_if_it_cant_be_left() {
    let lab = Lab::new();
    let id = lab.succeed("create_project", json!({"name": "Luna"})).data["project"].clone();
    let check = |answer: Answer, code: Value, sentence: &str| {
        assert_eq!(answer.data["next"], json!([code]));
        assert!(answer.text.lines().last().unwrap().contains(sentence), "{}", answer.text);
        answer
    };
    let run = |name, input: Value| {
        let mut input = input;
        input["project"] = id.clone();
        lab.succeed(name, input)
    };
    let add_model = json!({"next": "add_model"});
    check(run("change_settings", json!({"method": "print-service"})), add_model, "luna has no 3D model yet");
    run("add_files", json!({"files": [lab.model()]}));
    let leaning = run("set_base", json!({"name": "leaning"}));
    check(
        leaning,
        json!({"next": "look_how_it_stands"}),
        "Next: look at the figure. If the wrong side is up",
    );
    let toppling = run("set_base", json!({"name": "toppling"}));
    check(toppling, json!({"next": "change_stand"}), "Next: change how it stands");
    run("change_settings", json!({"method": "filament-0.4"}));
    let hopeless = run("set_base", json!({"name": "hopeless"}));
    let problem = hopeless.data["print_check"]["problems"][0]["id"].as_str().unwrap().to_owned();
    let sentence = format!("Next: look closely at the place of \"{problem}\"");
    check(hopeless, json!({"next": "look_at", "problem": problem}), &sentence);

    run("set_base", json!({"name": ""}));
    let fixed = run("repair", json!({"action": "fix"}));
    let count = "Next: look at the figure and count its legs";
    check(fixed, json!({"next": "count_and_export"}), count);
    *lock(&lab.workshop.roll) = 90.0;
    let photo = run("add_files", json!({"files": [lab.cut_out()]}));
    let turn = json!({"next": "turn_up", "up": "x", "only_if_from_side": false});
    check(photo, turn, "Next: turn the figure with change_settings(up=\"x\")");
    *lock(&lab.workshop.roll) = 0.0;
    *lock(&lab.workshop.tilt) = 80.0;
    let from_above = run("change_settings", json!({"height_mm": 71}));
    assert_eq!(next(&from_above).0, ["turn_up", "count_and_export"]);
    *lock(&lab.workshop.tilt) = 0.0;
    run("change_settings", json!({"height_mm": 70}));

    // Somebody has deleted a part of the cache.
    let cache = lab.file("luna", "cache");
    let is_comparison = |name: &str| name.starts_with("comparison-");
    for file in fs::read_dir(&cache).unwrap().map(|file| file.unwrap()) {
        if is_comparison(&file.file_name().to_string_lossy()) {
            fs::remove_file(file.path()).unwrap();
        }
    }
    let compare = "Next: compare the figure with the photo (compare_with_photos).";
    check(run("get_project", json!({})), json!({"next": "compare"}), compare);
    fs::remove_dir_all(&cache).unwrap();
    check(run("get_project", json!({})), json!({"next": "make_figure"}), "hasn't been made yet");

    let glass = lab.picture(80, "glass.png", |_, _| 100);
    let glass = run("add_files", json!({"files": [glass]}));
    let failed = json!({"photo": "photo-2", "failed": "the cut-out of photo-2 shows no subject"});
    assert_eq!(glass.data["photo_match"], failed);
    let correct = json!({"next": "correct_cut_out", "photo": "photo-2"});
    check(glass, correct, "Next: correct the cut-out of photo-2 (cut_out)");
    let plain = lab.folder.path().join("plain.png");
    image::RgbImage::from_pixel(80, 80, image::Rgb([200; 3])).save(&plain).unwrap();
    run("undo", json!({}));
    // As long as another photo has a cut-out, one without doesn't matter.
    let beside = run("add_files", json!({"files": [&plain]}));
    check(beside, json!({"next": "count_and_export"}), count);
    let alone = run("cut_out", json!({"photo": "photo-1", "subjects": [0]}));
    let give = json!({"next": "give_cut_out", "photo": "photo-3"});
    check(alone, give, "Next: give photo-3 a cut-out (cut_out)");
}

#[test]
fn facts_say_as_much_as_the_sentences() {
    let lab = Lab::new();
    *lock(&lab.workshop.side) = -130.0;
    let id = lab.project();
    let raised = lab.succeed("set_base", json!({"project": id, "name": "raised"})).data;
    assert_eq!(raised["print_check"]["base_top_mm"], 4.0);
    let made_up = json!({"note": "made_up", "share": 0.113, "at": [0.0, 0.0, 74.0]});
    let foot = json!({"note": "raised_foot", "at": [0.0, 0.0, 74.0], "above_mm": 2.2});
    assert_eq!(raised["notes"], json!([made_up, foot]));
    assert_eq!(
        raised["photo_answer"],
        json!({"answer": "matches", "within_mm": 0.8, "may_differ": null, "unclear": 0})
    );
    let turn = json!({"photo": "photo-1", "from": -130.0, "turn": 180.0});
    assert_eq!(raised["photo_match"]["turn_to_front"], turn);
    let photo = &raised["photo_match"]["photos"][0];
    assert_eq!((&photo["up"], &photo["is_steep"]), (&json!("z"), &json!(false)));
    assert_eq!(photo["camera"]["from_world"].as_array().unwrap().len(), 12);

    let repaired = lab.succeed("repair", json!({"project": id, "action": "fix"})).data;
    assert_eq!(repaired["repaired"], json!({"count": 1, "later": 0}));
    let on_purpose = json!({
        "thickened": 1, "thickened_up_to_mm": 0.4, "taken_off": 0, "smoothed": 0, "holes_closed": 0, "legs_up_to_mm": 0.0,
        "cut_flat": 0, "feet_up_to_mm": 0.3,
    });
    assert_eq!(repaired["on_purpose"], on_purpose);

    // Nobody can lay the figure over a photo if it isn't known from where that was taken.
    *lock(&lab.workshop.verdict) = Some(Verdict::NoFit);
    let unclear = lab.succeed("change_settings", json!({"project": id, "height_mm": 80})).data;
    assert_eq!(unclear["photo_answer"], json!({"answer": "unclear"}));
    let photo = &unclear["photo_match"]["photos"][0];
    assert_eq!((&photo["camera"], &photo["up"]), (&Value::Null, &Value::Null));
}

/// With one photo, one problem and one repair, nobody would notice if a fact came from the wrong one.
#[test]
fn facts_come_from_the_right_one_of_several() {
    let lab = Lab::new();
    let id = lab.project();
    lab.succeed("add_files", json!({"project": id, "files": [lab.cut_out()]}));
    let project = lab.engine.load(&id).unwrap();
    let mut known = lab.engine.known(&id, &project).unwrap();
    let Photos::Compared { ids, comparison } = &known.photos else { panic!("nothing was compared") };
    let (ids, one) = (ids.clone(), comparison.photos[0].clone());
    let place = |size, z, is_sure| Difference {
        kind: if size > 5.0 { Kind::Extra } else { Kind::Missing },
        size,
        in_photo: Vec2::ZERO,
        on_figure: Vec3::Z * z,
        is_sure,
    };
    let mut answer = |verdicts: [Verdict; 2], first: Vec<Difference>, second: Vec<Difference>| {
        let photos = [(verdicts[0], 0.4, first), (verdicts[1], 0.7, second)];
        let photos = photos.map(|(verdict, error, differences)| PhotoResult {
            verdict,
            error,
            differences,
            ..one.clone()
        });
        let comparison = Comparison { photos: photos.into(), depth_checked: true };
        known.photos = Photos::of(ids.clone(), Ok(comparison), &known.facts);
        facts::data(Answers::of(&id, &project, Some(&known)))
    };
    let differs = answer(
        [Verdict::Differs; 2],
        vec![place(3.1, 60.0, true)],
        vec![place(5.2, -0.5, true), place(4.0, 9.0, true), place(9.9, 9.0, false)],
    );
    assert_eq!(differs["photo_answer"], json!({"answer": "differs", "kind": "extra", "size_mm": 5.2}));
    let photo = &differs["photo_match"]["photos"][1];
    assert_eq!((&photo["photo"], &photo["measurement_error_mm"]), (&json!("photo-2"), &json!(0.7)));
    // The feet reach into the base, where nobody can look at them.
    let heights = [0, 1, 2].map(|index| photo["differences"][index]["at"][2].as_f64().unwrap());
    assert_eq!(heights, [4.0, 13.0, 13.0]);
    let matches = answer([Verdict::Matches, Verdict::NoFit], vec![], vec![]);
    let expected = json!({"answer": "matches", "within_mm": 0.4, "may_differ": null, "unclear": 1});
    assert_eq!(matches["photo_answer"], expected);
    let matches = answer(
        [Verdict::Matches; 2],
        vec![place(2.0, 9.0, false)],
        vec![place(1.0, 9.0, false), place(3.0, 9.0, false)],
    );
    let expected = json!({"answer": "matches", "within_mm": 0.7, "may_differ": {"kind": "missing", "size_mm": 3.0}, "unclear": 0});
    assert_eq!(matches["photo_answer"], expected);

    let at = known.facts.stand.spot(vec3(0.0, 0.0, 74.0));
    known.facts.notes = vec![
        Note::LooseParts { count: 3, at, length: 0.1 },
        Note::TookOff { index: 1, length: 0.2 },
        Note::RepairWithoutEffect { index: 0 },
    ];
    let notes = facts::data(Answers::of(&id, &project, Some(&known)))["notes"].take();
    let expected = json!([
        {"note": "loose_parts", "count": 3, "at": [0.0, 0.0, 74.0], "in_model": [0.0, 0.0, 1.0], "length_mm": 7.0},
        {"note": "took_off", "repair": 2, "length_mm": 14.0},
        {"note": "repair_without_effect", "repair": 1},
    ]);
    assert_eq!(notes, expected);
}

#[test]
fn thin_parts_are_counted_before_they_get_thicker() {
    let shared = Shared::new();
    let fix = |must, count_first| json!({"next": "fix", "must": must, "count_first": count_first});
    assert_eq!(shared.run("check_print", json!({})).data["next"][0], fix(true, false), "only a leg is thin");
    // This one also finds two thin parts, each as soon as the problem before it is solved.
    shared.run("change_settings", json!({"method": "print-service"}));
    assert_eq!(shared.run("check_print", json!({})).data["next"][0], fix(false, true));
    shared.run("set_base", json!({"name": "hidden"}));
    let repaired = shared.run("repair", json!({"action": "fix"})).data["repaired"].take();
    assert_eq!(repaired, json!({"count": 3, "later": 2}));
}

#[test]
fn a_project_tells_its_last_exports() {
    let shared = Shared::new();
    let file = shared.lab.file(&shared.id, "project.json");
    shared.run("export", json!({}));
    let mut project: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let one = project["exports"][0].clone();
    let exports = (1..=20).map(|number| {
        let mut export = one.clone();
        export["file"] = format!("/{number}.3mf").into();
        export
    });
    project["exports"] = exports.collect();
    fs::write(&file, project.to_string()).unwrap();
    let told = shared.run("get_project", json!({})).data["exports"].take();
    let told: Vec<_> =
        told.as_array().unwrap().iter().map(|export| export["file"].as_str().unwrap()).collect();
    assert_eq!((told.len(), told[0], told[14]), (15, "/6.3mf", "/20.3mf"));
}

#[test]
fn a_list_tells_how_each_project_is() {
    let lab = Lab::new();
    lab.workshop.is_unsure.store(true, SeqCst);
    let id = lab.project();
    let line = |project: &str| {
        let list = lab.succeed("list_projects", json!({})).data["projects"].take();
        list.as_array().unwrap().iter().find(|line| line["project"] == project).unwrap().clone()
    };
    let luna = line(&id);
    let changed = &luna["changed"];
    let answer = json!({"answer": "matches", "within_mm": 0.8, "may_differ": {"kind": "missing", "size_mm": 3.1}, "unclear": 0});
    let expected = json!({
        "project": id, "name": "Luna", "changed": changed, "height_mm": 70.0, "method": "filament-0.4",
        "state": "Print check NOT passed, 1 problem; the outline may differ from the photo by 3.1 mm.",
        "has_model": true, "drafts": 0, "passed": false, "problems": 1, "warnings": 0, "photo_answer": answer,
    });
    assert_eq!(luna, expected);

    *lock(&lab.workshop.verdict) = Some(Verdict::Differs);
    lab.succeed("change_settings", json!({"project": id, "method": "print-service", "height_mm": 80}));
    let luna = line(&id);
    let found = [&luna["passed"], &luna["problems"], &luna["warnings"]];
    assert_eq!(found, [&json!(true), &json!(0), &json!(3)]);
    assert_eq!(luna["photo_answer"], json!({"answer": "differs", "kind": "missing", "size_mm": 3.1}));

    lab.succeed("create_project", json!({"name": "Bello"}));
    let bello = line("bello");
    let found = [&bello["has_model"], &bello["passed"], &bello["photo_answer"]["answer"]];
    assert_eq!(found, [&json!(false), &json!(null), &json!("no_photo")]);
    spoil(&lab, "bello", "");
    assert!(line("bello")["problem"].as_str().unwrap().contains("is damaged"));
}

/// The project of a test, with calls by a person and an agent.
struct Shared {
    lab: Lab,
    id: String,
}

impl Shared {
    fn new() -> Self {
        let lab = Lab::new();
        let id = lab.project();
        Self { lab, id }
    }

    fn run_for(&self, by: &Caller, name: &str, input: Value) -> Answer {
        let mut input = input;
        input["project"] = self.id.clone().into();
        self.lab.run_for(by, name, input, PATIENCE)
    }

    /// Runs an operation for the person.
    fn run(&self, name: &str, input: Value) -> Answer {
        self.run_for(&Caller::Person, name, input)
    }

    fn history(&self) -> Vec<Value> {
        self.run("get_project", json!({})).data["history"].as_array().unwrap().clone()
    }

    /// Ids of the changes that weren't undone, the latest first.
    fn ids(&self) -> Vec<Value> {
        let done = self.history().into_iter().rev().filter(|change| change["undone"] == false);
        done.map(|change| change["id"].clone()).collect()
    }
}

#[test]
fn every_change_is_told_as_a_fact() {
    let shared = Shared::new();
    let (lab, place) = (&shared.lab, [0.0, 8.0, 39.0]);
    let thicker = json!({"action": "thicken", "at": [10.0, 5.0, 11.0], "radius_mm": 7.0, "amount_mm": 0.4});
    let smooth = json!({"action": "smooth", "at": place, "radius_mm": 7.0, "strength": 0.5});
    let cut = json!({"action": "cut-flat", "amount_mm": 2.0});
    let painted = lab.picture(80, "other.png", |x, _| if x > 9 { 255 } else { 0 });
    let its_name = format!("photo-2-cut-out-{}.png", crate::disk::fingerprint(fs::read(&painted).unwrap()));
    let changes = [
        ("add_files", json!({"files": [lab.model()]}), json!({"model": "model-2"})),
        ("add_files", json!({"files": [lab.cut_out()]}), json!({"photos_added": ["photo-2"]})),
        (
            "cut_out",
            json!({"photo": "photo-2", "file": painted}),
            json!({"cut_outs": [{"photo": "photo-2", "cut_out": {"file": its_name}}]}),
        ),
        ("cut_out", json!({"photo": "photo-2", "subjects": [0]}), json!({"photos_taken_out": ["photo-2"]})),
        (
            "change_settings",
            json!({"model": "model-1", "method": "print-service", "turn": 20, "up": "-z", "level": false}),
            json!({"model": "model-1", "method": "print-service", "turn": 20.0, "up": "-z", "level": false}),
        ),
        (
            "change_settings",
            json!({"method": "filament-0.4", "turn": 0, "up": "z", "level": true}),
            json!({"method": "filament-0.4", "turn": 0.0, "up": "z", "level": true, "automatic": ["stand"]}),
        ),
        ("repair", json!({"action": "fix"}), json!({"repairs_added": [thicker]})),
        (
            "repair",
            json!({"action": "smooth", "at": place, "radius_mm": 7}),
            json!({"repairs_added": [smooth]}),
        ),
        ("repair", json!({"action": "cut-flat", "amount_mm": 2}), json!({"repairs_added": [cut]})),
        (
            "set_base",
            json!({"shape": "round", "name": "Luna", "font": "serif", "margin_mm": 6, "sink_mm": 2}),
            json!({"base": {"shape": "round", "name": "Luna", "font": "serif", "margin_mm": 6.0, "sink_mm": 2.0}}),
        ),
        ("set_base", json!({"height_mm": 5}), json!({"base": {"height_mm": 5.0}})),
        ("set_base", json!({"height_mm": 4, "name": ""}), json!({"base": {"height_mm": 4.0, "name": ""}})),
    ];
    let mut expected =
        vec![json!({"started": true}), json!({"model": "model-1", "photos_added": ["photo-1"]})];
    for (name, input, changed) in changes {
        let answer = shared.run(name, input);
        assert!(!answer.failed, "{answer:?}");
        expected.push(changed);
    }
    // Back to where there were no repairs yet.
    let earlier = shared.ids()[6].clone();
    let answer = shared.run("undo", json!({"back_to": earlier}));
    assert!(answer.text.starts_with("Done: went back to how it was after 7-"), "{}", answer.text);
    let base = json!({"shape": "oval", "font": "script", "margin_mm": 5.0, "sink_mm": 1.0});
    let automatic = json!(["stand", "base"]);
    expected
        .push(json!({"automatic": automatic, "base": base, "repairs_taken_back": [thicker, smooth, cut]}));

    let history = shared.history();
    let changed: Vec<_> = history.iter().map(|change| change["changed"].clone()).collect();
    assert_eq!(changed, expected);
    // Without a figure, nobody knows where these places are.
    fs::remove_dir_all(lab.file(&shared.id, "cache")).unwrap();
    let repair = &shared.history()[9]["changed"]["repairs_added"][0];
    let unknown = json!({"action": "smooth", "at": null, "radius_mm": 7.0, "strength": 0.5});
    assert_eq!(*repair, unknown);
}

#[test]
fn undo_takes_back_only_what_a_person_meant() {
    let shared = Shared::new();
    shared.run("change_settings", json!({"height_mm": 80}));
    let meant = shared.ids()[0].clone();
    shared.run("change_settings", json!({"height_mm": 90}));
    let (reason, text) = refusal(shared.run("undo", json!({"change": meant})));
    assert_eq!(reason, json!({"refusal": "changed"}));
    assert!(text.starts_with("The project has changed since then"), "{text}");
    let answer = shared.run("undo", json!({"change": shared.ids()[0]}));
    assert!(answer.text.starts_with("Undone: set the height to 90 mm (a person)."), "{}", answer.text);

    // Another change takes the same place in the list. It is not the one that somebody meant.
    let undone = shared.history().last().unwrap()["id"].clone();
    let answer = shared.run("undo", json!({"redo": true, "change": undone}));
    assert!(answer.text.starts_with("Brought back: set the height to 90 mm"), "{}", answer.text);
    shared.run("undo", json!({}));
    shared.run("change_settings", json!({"height_mm": 100}));
    assert!(shared.run("undo", json!({"change": undone})).failed);
    assert_eq!(shared.lab.recipe(&shared.id).height_mm, 100.0);
}

#[test]
fn going_back_loses_nothing() {
    let shared = Shared::new();
    for height in [80, 90, 100] {
        shared.run("change_settings", json!({"height_mm": height}));
    }
    let height = || shared.lab.recipe(&shared.id).height_mm;
    let ids = shared.ids();
    let codex = Caller::agent("Codex");
    let answer = shared.run_for(&codex, "undo", json!({"back_to": ids[2]}));
    let done = format!(
        "Done: went back to how it was after {} (set the height to 80 mm).",
        ids[2].as_str().unwrap()
    );
    assert!(answer.text.starts_with(&done), "{}", answer.text);
    assert_eq!((height(), shared.history().len()), (80.0, 6));
    assert_eq!(shared.history()[5]["by"]["name"], "Codex");
    shared.run("undo", json!({}));
    assert_eq!(height(), 100.0);

    // What was undone would be gone after a new change. So it is only brought back.
    let undone = shared.history()[5]["id"].clone();
    let (_, text) = refusal(shared.run("undo", json!({"back_to": undone})));
    assert!(text.ends_with("was undone. Bring it back with redo."), "{text}");
    let (reason, _) = refusal(shared.run("undo", json!({"back_to": "3-0000"})));
    assert_eq!(reason, json!({"refusal": "changed"}));
    let (_, text) = refusal(shared.run("undo", json!({"back_to": ids[3], "steps": 2})));
    assert_eq!(text, "back_to takes no other values.");
    let now = shared.run("undo", json!({"back_to": ids[0]}));
    assert!(now.text.starts_with("Everything was already like that."), "{}", now.text);
    // Like every new change, it takes the place of what was undone.
    shared.run("undo", json!({"back_to": ids[2]}));
    assert_eq!((height(), shared.history().len()), (80.0, 6));
    assert!(shared.run("undo", json!({"redo": true})).failed);
}

/// Before a person allows an export, they should see that an agent has taken back what they did.
#[test]
fn an_agent_leaves_a_trace_if_it_undoes_what_others_did() {
    let shared = Shared::new();
    let codex = Caller::agent("Codex");
    for height in [80, 90] {
        shared.run("change_settings", json!({"height_mm": height}));
    }
    let answer = shared.run_for(&codex, "undo", json!({"steps": 2}));
    let done = "Undone: set the height to 90 mm (a person); set the height to 80 mm (a person). This is a change of its \
                own, which undo takes back.\n";
    assert!(answer.text.starts_with(done), "{}", answer.text);
    let last = shared.history().pop().unwrap();
    assert_eq!((&last["by"]["name"], &last["undone"]), (&json!("Codex"), &json!(false)));
    assert_eq!(last["changed"], json!({"height_mm": 70.0}));

    // Another change of the agent doesn't hide what the person did either.
    shared.run_for(&codex, "set_base", json!({"height_mm": 5}));
    let heights = |history: Vec<Value>| -> Vec<Value> {
        history.iter().map(|change| change["changed"]["height_mm"].clone()).collect()
    };
    assert_eq!(heights(shared.history())[2..], [json!(80.0), json!(90.0), json!(70.0), json!(null)]);
    // That one is its own.
    let answer = shared.run_for(&codex, "undo", json!({}));
    assert!(answer.text.starts_with("Undone: made the base 5 mm high (Codex).\n"), "{}", answer.text);
    assert_eq!((shared.history().len(), &shared.history()[5]["undone"]), (6, &json!(true)));

    // The person takes back everything, also their own change of 90 mm. The agent brings that back.
    shared.run("undo", json!({"steps": 2}));
    let answer = shared.run_for(&codex, "undo", json!({"redo": true}));
    let done = "Brought back: set the height to 90 mm (a person). This is a change of its own";
    assert!(answer.text.starts_with(done), "{}", answer.text);
    let last = shared.history().pop().unwrap();
    assert_eq!((&last["by"]["name"], &last["changed"]), (&json!("Codex"), &json!({"height_mm": 90.0})));
}

#[test]
fn a_figure_that_somebody_saw_is_the_one_that_is_meant() {
    let shared = Shared::new();
    let seen = shared.run("check_print", json!({})).data["figure"].clone();
    shared.run_for(&Caller::agent("Codex"), "change_settings", json!({"height_mm": 80}));
    let smooth = |figure: &Value| {
        let repair = json!({"action": "smooth", "at": [0, 8, 39], "radius_mm": 7, "figure": figure});
        shared.run("repair", repair)
    };
    let changed = json!({"refusal": "changed"});
    assert_eq!(refusal(smooth(&seen)).0, changed);
    assert_eq!(refusal(shared.run("export", json!({"figure": seen}))).0, changed);
    assert!(shared.lab.recipe(&shared.id).repairs.is_empty());
    assert!(!shared.lab.file(&shared.id, "export").exists());

    let now = shared.run("check_print", json!({})).data["figure"].clone();
    let repaired = smooth(&now).data["figure"].clone();
    let exported = shared.run("export", json!({"figure": repaired, "open_in_slicer": true})).data;
    assert_eq!((&exported["figure"], &exported["opened_in"]), (&repaired, &json!("TestSlicer")));
    assert_eq!(exported["files"].as_array().unwrap().len(), 3);
}

/// The files for the printer don't follow the project. A person shouldn't print an old figure by mistake.
#[test]
fn tells_if_the_exported_files_are_out_of_date() {
    let shared = Shared::new();
    let look = || {
        let answer = shared.run("get_project", json!({}));
        let is_said = answer.text.contains(" The figure has changed since then.");
        (answer.data["changed_since_export"].clone(), is_said)
    };
    assert_eq!(look(), (Value::Null, false));
    shared.run("change_settings", json!({"height_mm": 80}));
    shared.run("export", json!({}));
    assert_eq!(look(), (json!(false), false));
    // Neither the photos nor the name of the project are printed.
    shared.run("add_files", json!({"files": [shared.lab.cut_out()]}));
    shared.run("change_settings", json!({"name": "Bello"}));
    assert_eq!(look(), (json!(false), false));
    shared.run("set_base", json!({"name": "Bello"}));
    assert_eq!(look(), (json!(true), true));
    shared.run("undo", json!({}));
    assert_eq!(look(), (json!(false), false));
    shared.run("undo", json!({"steps": 2}));
    assert_eq!(look(), (json!(true), true));
    // The change that was exported is gone.
    shared.run("change_settings", json!({"height_mm": 90}));
    assert_eq!(look(), (json!(true), true));

    // Earlier versions didn't note what they exported.
    let file = shared.lab.file(&shared.id, "project.json");
    let mut project: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    project["format"] = 1.into();
    project["exports"][0].as_object_mut().unwrap().remove("change").unwrap();
    fs::write(&file, project.to_string()).unwrap();
    assert_eq!(look(), (Value::Null, false));
    shared.run("export", json!({}));
    assert_eq!(look(), (json!(false), false));
    let project: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(project["format"], 5, "earlier versions can't read it any more, and say so");
}

#[test]
fn a_project_gets_another_name() {
    let shared = Shared::new();
    let made = lock(&shared.lab.workshop.made).len();
    let answer = shared.run("change_settings", json!({"name": " Bello "}));
    let done = "Done: renamed the project from \"Luna\" to \"Bello\".\nPrint check";
    assert!(answer.text.starts_with(done), "{}", answer.text);
    assert_eq!(lock(&shared.lab.workshop.made).len(), made, "nothing is made again");
    let project = shared.run("get_project", json!({})).data;
    assert_eq!((&project["project"], &project["name"]), (&json!("luna"), &json!("Bello")));
    assert_eq!(project["history"].as_array().unwrap().len(), 2, "it is no change of the figure");

    let both = shared.run("change_settings", json!({"name": "Bello", "height_mm": 80}));
    let done = "The project already has this name.\nDone: set the height to 80 mm.\n";
    assert!(both.text.starts_with(done), "{}", both.text);
    // Either everything is done or nothing.
    assert!(shared.run("change_settings", json!({"name": "Rex", "height_mm": 800})).failed);
    assert!(shared.run("change_settings", json!({"name": "two\nlines"})).failed);
    assert_eq!(shared.run("get_project", json!({})).data["name"], "Bello");
    let files = shared.run("export", json!({})).data["files"].clone();
    assert!(files[0].as_str().unwrap().ends_with("/luna/export/Bello-not-passed.3mf"), "{files}");
}
