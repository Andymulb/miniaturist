//! Exporting and deleting, which a person has to confirm when an agent asks for it.

use super::*;
use crate::{facts::data, operations::Language, project::Project, words::Captions, work::Doing};

/// An engine that can be opened in a browser, and a project in it.
fn lab_with_address(times: Times) -> (Lab, String) {
    let lab = Lab::with_times(times);
    lab.engine.address.set("http://127.0.0.1:4747".into()).unwrap();
    let id = lab.project();
    (lab, id)
}

/// Lets an agent ask for something and returns the id of the work.
fn ask(lab: &Lab, name: &str, input: Value) -> String {
    let answer = lab.run_for(&Caller::agent("Claude Code"), name, input, PATIENCE);
    let work = answer.work.clone().unwrap_or_else(|| panic!("{answer:?}"));
    let address = format!("http://127.0.0.1:4747/#work={work}");
    assert_eq!(answer.data["confirm_at"], address);
    assert!(!answer.failed && answer.text.contains(&format!(" {address} ")), "{answer:?}");
    work
}

/// Clicks for a person. Returns false if nobody asks any more.
fn click(lab: &Lab, work: &str, yes: bool) -> bool {
    lab.engine.works.click(work, yes)
}

fn exported(lab: &Lab, id: &str) -> Vec<String> {
    let files = fs::read_dir(lab.file(id, "export")).into_iter().flatten();
    let mut names: Vec<_> = files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn the_picture_for_approval_speaks_the_language_of_whoever_exports() {
    let lab = Lab::new();
    let id = lab.project();
    let project = lab.engine.load(&id).unwrap();
    let known = lab.engine.known(&id, &project).unwrap();
    let lines = |language| Captions::of(&known, &project, language).lines;
    let english = lines(Language::En);
    assert_eq!(english[..2], ["Luna", "Size: 40 x 24 x 74 mm with its base"]);
    assert_eq!(
        english[2],
        "Seen from the side of the photo, the outline matches the photo to within 0.8 mm."
    );
    let german = lines(Language::De);
    assert_eq!(german[..2], ["Luna", "Größe: 40 × 24 × 74 mm mit Sockel"]);
    assert_eq!(german[2], "Von der Seite des Fotos gesehen, passt der Umriss bis auf 0,8 mm zum Foto.");
    assert!(german[3].contains(". ") && german.len() == 4, "{german:?}");
}

#[test]
fn an_agent_exports_after_a_click() {
    let (lab, id) = lab_with_address(Times::default());
    let work = ask(&lab, "export", json!({"project": id, "open_in_slicer": true}));
    let folder = lab.file(&id, "export");
    assert_eq!(
        json!(lab.engine.works.now()),
        json!([{
            "work": work,
            "operation": "export",
            "project": id,
            "by": {"kind": "agent", "name": "Claude Code"},
            "doing": null,
            "progress": null, "is_beside": false,
            "asks": {
                "name": "Luna",
                "load_bytes": null, "with_licence": false,
                "folder": folder,
                "open_in_slicer": true,
                "passed": false,
                "changes": [],
                "before": null,
            },
        }])
    );
    let still_open =
        lab.run_for(&Caller::agent("Claude Code"), "wait", json!({"work": work}), Duration::ZERO);
    assert_eq!(still_open.work.as_deref(), Some(&*work));
    let sentence = format!("If they agree, the files go to {} at once", folder.display());
    assert!(still_open.text.contains(&sentence), "{}", still_open.text);
    let question = "Export \"Luna\"? Only a person may decide this";
    assert!(still_open.text.starts_with(question), "{}", still_open.text);
    assert_eq!(exported(&lab, &id), [""; 0]);

    assert!(click(&lab, &work, true) && !click(&lab, &work, true), "the first click counts");
    let answer = lab.succeed("wait", json!({"work": work}));
    for part in [
        "Size: 40 x 24 x 74 mm with its base",
        "Print method: filament, 0.4 mm nozzle",
        "Can it be printed? Print check NOT passed, 1 problem: a leg is 1.9 mm thick at 7 mm above the base and should have 2.5 mm.",
        "Does it match the photo? Seen from where the photo was taken, the outline matches to within 0.8 mm; depth and details inside the outline are not checked.",
        "Good to know: At least 11 % of the surface was missing in the raw model and is made up, the largest part near [0, 0, 74].",
    ] {
        assert!(answer.text.lines().any(|line| line == part), "{part}: {}", answer.text);
    }
    let files = ["Luna-not-passed.3mf", "Luna-not-passed.png", "Luna-not-passed.stl"];
    assert_eq!(exported(&lab, &id), files);
    assert!(answer.text.contains("Luna-not-passed.3mf"), "{}", answer.text);
    assert!(answer.text.contains("The 3MF file is open in TestSlicer."), "{}", answer.text);

    let export = &lab.engine.load(&id).unwrap().exports[0];
    assert_eq!((&export.by, export.confirmed), (&Caller::agent("Claude Code"), true));
    let project = lab.succeed("get_project", json!({"project": id}));
    assert!(project.text.contains("(Claude Code, confirmed by a person)"), "{}", project.text);
}

#[test]
fn nothing_happens_without_a_yes() {
    let (lab, id) = lab_with_address(Times::default());
    let export = json!({"project": id});
    let deletion = json!({"project": id});

    let work = ask(&lab, "export", export.clone());
    assert!(click(&lab, &work, false));
    assert_eq!(lab.refuse("wait", json!({"work": work})), "The answer was \"No\", so nothing was done.");

    let work = ask(&lab, "delete_project", deletion.clone());
    lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    let answer = lab.refuse("wait", json!({"work": work}));
    assert!(answer.contains("The project has changed since"), "{answer}");
    assert!(!click(&lab, &work, true));

    let work = ask(&lab, "delete_project", deletion);
    lab.succeed("cancel", json!({"work": work}));
    assert!(!click(&lab, &work, true));

    // A newer question takes the place of an older one.
    let work = ask(&lab, "export", export.clone());
    let newer = ask(&lab, "export", export.clone());
    let answer = lab.refuse("wait", json!({"work": work}));
    assert!(answer.contains("A newer question"), "{answer}");
    assert!(!click(&lab, &work, true) && click(&lab, &newer, false));

    // An export doesn't change the figure, so a question stays open.
    let work = ask(&lab, "export", export.clone());
    lab.succeed("export", export);
    assert!(click(&lab, &work, true));
    lab.succeed("wait", json!({"work": work}));
    assert_eq!(exported(&lab, &id).len(), 6);
}

/// Whatever the person has done since: they should allow nothing that they don't know of.
#[test]
fn a_question_names_all_that_agents_have_changed() {
    let (lab, id) = lab_with_address(Times::default());
    let input = |mut values: Value| {
        values["project"] = id.clone().into();
        values
    };
    let claude = |name, values| {
        let answer = lab.run_for(&Caller::agent("Claude Code"), name, input(values), PATIENCE);
        assert!(!answer.failed && answer.work.is_none(), "{answer:?}");
    };
    let asked = |yes| {
        let work = ask(&lab, "export", input(json!({})));
        let asks = data(&lab.engine.works.now()[0].asks);
        assert!(click(&lab, &work, yes));
        lab.run("wait", json!({"work": work}));
        let changed: Vec<_> =
            asks["changes"].as_array().unwrap().iter().map(|it| it["changed"].clone()).collect();
        (changed, asks["before"].clone())
    };
    let figure = || lab.succeed("check_print", input(json!({}))).data["figure"].clone();
    let whole = figure();
    claude("repair", json!({"action": "remove", "at": [0, 0, 60]}));
    claude("change_settings", json!({"height_mm": 90, "turn": 20}));
    // More than enough figures for the first one to be deleted. Another height counts instead of the agent's.
    for height in 71..=76 {
        lab.succeed("change_settings", input(json!({"height_mm": height})));
    }
    let removed = |z: f32| data(json!({"repairs_added": [{"action": "remove", "at": [0.0, 0.0, z]}]}));
    let (changed, before) = asked(false);
    assert_eq!(changed, [removed(64.8), json!({"turn": 20.0})]);
    assert_eq!(before, json!({"figure": whole, "base_top_mm": 4.0}));
    assert!(lab.engine.folder(&id).join("cache").join(whole.as_str().unwrap()).join("finished.ply").exists());

    // Going back to a time before a change takes it off the list, and so does an export that the person allows.
    let only_removed = lab.engine.load(&id).unwrap().change_id(2);
    lab.succeed("undo", input(json!({"back_to": only_removed})));
    assert_eq!(asked(true).0, [removed(60.0)]);
    assert_eq!(asked(false), (vec![], json!(null)));
    let allowed = figure();
    claude("set_base", json!({"height_mm": 5}));
    assert_eq!(asked(false).1["figure"], allowed);

    // Nobody has looked at what goes out under full control.
    lab.engine.set_full_control(true).unwrap();
    claude("export", json!({}));
    lab.engine.set_full_control(false).unwrap();
    assert_eq!(asked(false).0.len(), 1);
    lab.succeed("export", input(json!({})));
    assert_eq!(asked(false).0.len(), 0);
}

/// An agent that has done everything on its own shows what became of the first figure.
#[test]
fn a_figure_made_by_an_agent_is_compared_with_its_beginning() {
    let lab = Lab::new();
    lab.engine.address.set("http://127.0.0.1:4747".into()).unwrap();
    let claude = |name, input| lab.run_for(&Caller::agent("Claude Code"), name, input, PATIENCE);
    let first = claude("create_project", json!({"name": "Luna", "files": [lab.model()]}));
    claude("repair", json!({"project": "luna", "action": "remove", "at": [0, 0, 60]}));
    ask(&lab, "export", json!({"project": "luna"}));
    let asks = json!(lab.engine.works.now()[0].asks);
    assert_eq!(asks["before"]["figure"], first.data["figure"]);
    let whats: Vec<_> = asks["changes"].as_array().unwrap().iter().map(|it| it["what"].clone()).collect();
    assert_eq!(whats.len(), 3, "{whats:?}");
}

/// A person shouldn't be asked about a figure that has just changed: the click couldn't do anything.
#[test]
fn nobody_is_asked_about_an_old_figure() {
    let (lab, id) = lab_with_address(Times::default());
    let work =
        lab.run_for(&Caller::agent("Codex"), "export", json!({"project": id}), Duration::ZERO).work.unwrap();
    let is_drawing = || lab.engine.works.running(&id).is_some_and(|(_, step, _)| step == Doing::Drawing);
    until(|| is_drawing() || lab.engine.works.find(&work).unwrap().is_asking());
    lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    let answer = lab.refuse("wait", json!({"work": work}));
    assert!(answer.contains("The project has changed since"), "{answer}");
}

/// The name is in the question, in the files and in the picture for approval.
#[test]
fn a_new_name_voids_what_was_asked_with_the_old_one() {
    let (lab, id) = lab_with_address(Times::default());
    let input = json!({"project": id});
    let is_refused = |work: &str| {
        let answer = lab.refuse("wait", json!({"work": work}));
        assert!(answer.contains("The project has changed since"), "{answer}");
    };
    for name in ["export", "delete_project"] {
        let work = ask(&lab, name, input.clone());
        lab.succeed("change_settings", json!({"project": id, "name": format!("Rex {name}")}));
        assert!(!click(&lab, &work, true));
        is_refused(&work);
    }
    // Another agent or page renames it while the files are being made.
    for by in [Caller::Person, Caller::agent("Codex")] {
        let mut export = String::new();
        let rename = |project: &mut Project| {
            export = lab.run_for(&by, "export", input.clone(), Duration::ZERO).work.unwrap();
            until(|| lab.engine.works.running(&id).is_some_and(|(_, step, _)| step == Doing::Drawing));
            project.name += "!";
            Ok(())
        };
        let other = lab.engine.works.add("change_settings", &Caller::Person).unwrap();
        lab.engine.update(&id, &other, rename).unwrap();
        is_refused(&export);
    }
    assert_eq!(exported(&lab, &id), [""; 0]);
    // The same name again is no new one.
    let work = ask(&lab, "export", input);
    lab.succeed("change_settings", json!({"project": id, "name": "Rex delete_project!!"}));
    assert!(click(&lab, &work, true));
    lab.succeed("wait", json!({"work": work}));
}

/// The figure takes a while, so the question comes up while the agent isn't waiting.
#[test]
fn an_agent_hears_about_a_question_at_once() {
    let (lab, id) = lab_with_address(Times::default());
    let answer = lab.run_for(&Caller::agent("Codex"), "export", json!({"project": id}), Duration::ZERO);
    let work = answer.work.unwrap();
    until(|| lab.engine.works.find(&work).unwrap().is_asking());
    let start = Instant::now();
    let answer = lab.run_for(&Caller::agent("Codex"), "wait", json!({"work": work}), PATIENCE);
    assert!(answer.data["confirm_at"].is_string(), "{answer:?}");
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[test]
fn questions_get_old() {
    let (lab, id) = lab_with_address(Times { questions: Duration::from_millis(50), ..Times::default() });
    let work = ask(&lab, "export", json!({"project": id}));
    let answer = lab.refuse("wait", json!({"work": work}));
    assert!(answer.contains("Nobody answered in time"), "{answer}");
    assert!(!click(&lab, &work, true));
    assert_eq!(exported(&lab, &id), [""; 0]);
}

#[test]
fn full_control_needs_no_click() {
    let (lab, id) = lab_with_address(Times::default());
    lab.engine.set_full_control(true).unwrap();
    let lab = lab.restart();
    let run = |name| lab.run_for(&Caller::agent("Codex"), name, json!({"project": id}), PATIENCE);
    let answer = run("export");
    assert!(!answer.failed && answer.work.is_none(), "{answer:?}");
    lab.engine.set_full_control(false).unwrap();
    assert!(run("export").failed, "this engine has no address, so nobody can be asked");
    lab.engine.set_full_control(true).unwrap();
    run("delete_project");
    assert!(!lab.engine.folder(&id).exists());

    // Damaged settings don't give anybody control.
    fs::write(lab.engine.home().join(crate::engine::SETTINGS), "{\"full_control\": tru").unwrap();
    assert!(!lab.engine.full_control());
}

#[test]
fn an_agent_deletes_a_project_after_a_click() {
    let (lab, id) = lab_with_address(Times::default());
    let work = ask(&lab, "delete_project", json!({"project": id}));
    let asks = json!(lab.engine.works.now()[0].asks);
    assert_eq!((&asks["name"], &asks["folder"]), (&json!("Luna"), &json!(null)));
    assert!(click(&lab, &work, true));
    let answer = lab.succeed("wait", json!({"work": work}));
    assert_eq!(answer.text, "Deleted the project \"Luna\" (luna) with all its files.");
    assert!(lab.succeed("list_projects", json!({})).text.contains("no projects"));
    assert_eq!(fs::read_dir(lab.engine.home()).unwrap().count(), 1, "only the lock is left");
}

#[test]
fn the_side_of_the_photo_is_only_shown_if_it_is_known() {
    let lab = Lab::new();
    let id = lab.project();
    for (height, verdict, is_shown) in [(80, Verdict::Differs, true), (90, Verdict::NoFit, false)] {
        *lock(&lab.workshop.verdict) = Some(verdict);
        lab.succeed("change_settings", json!({"project": id, "height_mm": height}));
        let answer = lab.succeed("export", json!({"project": id}));
        let picture = image::open(&answer.pictures[0].file).unwrap().to_rgb8();
        assert_eq!(picture.width(), 1536, "the photo stands beside four views");
        let below = image::imageops::crop_imm(&picture, 0, picture.height() - 512, 512, 512).to_image();
        assert_eq!(below.pixels().any(|pixel| pixel != below.get_pixel(0, 0)), is_shown, "{verdict:?}");
    }
}

#[test]
fn exports_say_what_was_checked() {
    let lab = Lab::new();
    let id = lab.project();
    let folder = lab.folder.path().join("for the slicer");
    let export = || lab.succeed("export", json!({"project": id, "folder": folder}));
    let answer = export();
    assert_eq!(answer.pictures[0].file, folder.join("Luna-not-passed.png"));
    let picture = image::open(folder.join("Luna-not-passed.png")).unwrap();
    assert!(picture.width().max(picture.height()) <= 1568 && picture.width() > 1000);

    lab.succeed("repair", json!({"project": id, "action": "cut-flat", "amount_mm": 1}));
    lab.succeed(
        "repair",
        json!({"project": id, "action": "thicken", "at": [0, 0, 30], "radius_mm": 5,
        "amount_mm": 1}),
    );
    export();
    let second = export();
    assert!(folder.join("Luna.stl").exists());
    assert_eq!(second.data["files"][0], json!(folder.join("Luna-2.3mf")), "nothing is overwritten");
    for (file, passed) in [("Luna-not-passed.3mf", "NOT passed, 1 problem: a leg"), ("Luna-2.3mf", "passed.")]
    {
        let bytes = fs::read(folder.join(file)).unwrap();
        let mesh = files::read(&bytes, files::Format::ThreeMf).unwrap();
        assert_eq!(mesh.triangles.len(), 24);
        let notes = text_in(&bytes);
        assert!(notes.contains(&format!("Print check {passed}")), "{file}: {notes}");
        assert!(notes.contains("Good to know: At least 11 % of the surface was missing"), "{file}: {notes}");
        assert!(notes.contains("depth and details inside the outline are not checked."), "{file}: {notes}");
        let repairs = if passed == "passed." { "1 x thickened by up to 1 mm, 1 x cut flat, " } else { "" };
        let changes = format!("Changed on purpose: {repairs}feet thickened by up to 0.3 mm\n");
        assert!(notes.contains(&changes), "{file}: {notes}");
    }
    let text = lab.refuse("export", json!({"project": id, "folder": "prints"}));
    assert!(text.contains("isn't the absolute path of a folder"), "{text}");
}

/// The texts in a 3MF file, which is a ZIP archive.
fn text_in(three_mf: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(three_mf)).unwrap();
    let mut model = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("3D/3dmodel.model").unwrap(), &mut model).unwrap();
    model
}
