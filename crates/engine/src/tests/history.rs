//! Projects on disk: creating, changing, undoing, and files that are damaged or can't be used.

use super::*;
use crate::project::{CutOut, Project};

#[test]
fn a_new_project_holds_copies_of_its_files() {
    let lab = Lab::new();
    let answer = lab.succeed(
        "create_project",
        json!({"name": "Müller's Kater", "files": [lab.cut_out(), lab.model()], "height_mm": 90}),
    );
    assert_eq!(answer.data["project"], "muellers-kater");
    assert!(answer.text.contains("Started the project \"Müller's Kater\""), "{}", answer.text);
    let project = lab.engine.load("muellers-kater").unwrap();
    let (photo, model) = (&project.photos[0].file, &project.models[0].file);
    for (folder, copy, original) in [("photos", photo, "luna.png"), ("models", model, "luna.stl")] {
        let copy = fs::read(lab.file("muellers-kater", folder).join(copy)).unwrap();
        assert_eq!(copy, fs::read(lab.folder.path().join(original)).unwrap());
    }
    assert_eq!(lab.recipe("muellers-kater").height_mm, 90.0);
    // The same name again gives another folder.
    let again = lab.succeed("create_project", json!({"name": "Müllers Kater"}));
    assert_eq!(again.data["project"], "muellers-kater-2");
    assert!(again.text.contains("muellers-kater-2 has no 3D model yet"), "{}", again.text);
}

/// Whoever looks at the folder, and a crash at any moment, finds the whole project or nothing.
#[test]
fn a_new_project_appears_as_a_whole() {
    let lab = Lab::new();
    let folder = lab.engine.folder("luna");
    let first_sight = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            until(|| folder.exists());
            Project::load(&folder)
        });
        lab.project();
        watcher.join().unwrap()
    });
    assert_eq!(first_sight.unwrap().models.len(), 1);

    // What a crash leaves behind goes when the next engine starts.
    let rest = lab.engine.home().join(".incomplete-work-1/photos");
    fs::create_dir_all(&rest).unwrap();
    let _lab = lab.restart();
    assert!(!rest.parent().unwrap().exists());
}

#[test]
fn explains_what_is_wrong_with_files() {
    let lab = Lab::new();
    let folder = lab.folder.path();
    fs::write(folder.join("notes.txt"), "Luna likes fish").unwrap();
    fs::write(folder.join("broken.stl"), "solid luna\nfacet no").unwrap();
    File::create(folder.join("huge.stl")).unwrap().set_len(1_000_000_001).unwrap();
    for (file, reason) in [
        (PathBuf::from("luna.stl"), "isn't an absolute path"),
        (folder.join("missing.stl"), "There is no file"),
        (folder.to_path_buf(), "is a folder"),
        (folder.join("huge.stl"), "up to 1 GB"),
        (folder.join("notes.txt"), "notes.txt"),
        (folder.join("broken.stl"), "broken.stl"),
        (PathBuf::from("/dev/null"), "isn't a regular file"),
    ] {
        let text = lab.refuse("create_project", json!({"name": "Luna", "files": [lab.model(), file]}));
        assert!(text.contains(reason), "{text}");
    }
    assert!(!lab.engine.folder("luna").exists(), "a refused project leaves nothing behind");
    let text = lab.refuse("add_files", json!({"project": "luna", "files": [lab.model()]}));
    assert!(text.contains("no project \"luna\""), "{text}");
}

#[test]
fn a_photo_without_a_subject_stays_and_can_be_cut_out_by_hand() {
    let lab = Lab::new();
    let plain = lab.folder.path().join("plain.png");
    image::RgbImage::from_pixel(80, 80, image::Rgb([200, 200, 200])).save(&plain).unwrap();
    let answer = lab.succeed("create_project", json!({"name": "Luna", "files": [plain, lab.model()]}));
    assert!(answer.text.contains("cut_out takes"), "{}", answer.text);
    assert!(answer.text.contains("Not checked: there is no photo with a cut-out."), "{}", answer.text);
    assert!(answer.text.contains("Next: repair(action=\"fix\")"), "{}", answer.text);

    let text = lab.refuse("cut_out", json!({"project": "luna", "photo": "photo-1", "subjects": [1]}));
    assert!(text.contains("No subject was found in photo-1"), "{text}");
    let small = lab.cut_out_of(40, "small.png");
    let text = lab.refuse("cut_out", json!({"project": "luna", "photo": "photo-1", "file": small}));
    assert!(text.contains("40 x 40") && text.contains("80 x 80"), "{text}");
    let text = lab.refuse("cut_out", json!({"project": "luna", "photo": "photo-7", "file": small}));
    assert!(text.contains("no photo \"photo-7\""), "{text}");

    let answer =
        lab.succeed("cut_out", json!({"project": "luna", "photo": "photo-1", "file": lab.cut_out()}));
    assert!(
        answer.text.contains("Seen from where the photo was taken, the outline matches to within 0.8 mm; depth and details inside the outline are not checked."),
        "{}",
        answer.text
    );
    assert_eq!(answer.pictures.len(), 1);

    // White on black does as well, but a photo is no cut-out.
    let mask = |answer: &Answer| (answer.failed, lock(&lab.workshop.compared)[0].0.clone());
    let (_, transparent) = mask(&answer);
    let shape = lab.folder.path().join("shape.png");
    transparent.save(&shape).unwrap();
    lab.succeed("change_settings", json!({"project": "luna", "height_mm": 80}));
    let answer = lab.succeed("cut_out", json!({"project": "luna", "photo": "photo-1", "file": shape}));
    assert_eq!(mask(&answer), (false, transparent));
    let photo = lab.folder.path().join("photo.png");
    image::RgbImage::from_pixel(80, 80, image::Rgb([90, 120, 60])).save(&photo).unwrap();
    let text = lab.refuse("cut_out", json!({"project": "luna", "photo": "photo-1", "file": photo}));
    assert!(text.contains("photo.png has no transparency"), "{text}");

    // A photo that shows something else can go.
    let answer = lab.succeed("cut_out", json!({"project": "luna", "photo": "photo-1", "subjects": [0]}));
    assert!(answer.text.starts_with("Done: took photo-1 out of the project."), "{}", answer.text);
    assert!(answer.text.contains("Not checked: there is no photo with a cut-out."), "{}", answer.text);
    assert!(!answer.text.contains("(cut_out)"), "{}", answer.text);
}

#[test]
fn every_change_can_be_undone_and_brought_back() {
    let lab = Lab::new();
    let id = lab.project();
    let problem =
        lab.succeed("check_print", json!({"project": id})).data["print_check"]["problems"][0]["id"].clone();
    let changes = [
        ("repair", json!({"project": id, "action": "fix", "problem": problem})),
        ("add_files", json!({"project": id, "files": [lab.model(), lab.cut_out()]})),
        ("cut_out", json!({"project": id, "photo": "photo-2", "file": lab.cut_out()})),
        (
            "change_settings",
            json!({"project": id, "model": "model-1", "height_mm": 80, "method": "print-service",
            "turn": -20, "up": "-z", "level": false}),
        ),
        ("repair", json!({"project": id, "action": "remove", "at": [0, 0, 60]})),
        ("repair", json!({"project": id, "action": "cut-flat", "amount_mm": 2})),
        (
            "set_base",
            json!({"project": id, "shape": "round", "name": "Luna", "font": "serif", "height_mm": 5,
            "margin_mm": 6, "sink_mm": 2}),
        ),
    ];
    let states = |lab: &Lab| lab.engine.load(&id).unwrap().state().clone();
    let mut seen = vec![states(&lab)];
    for (name, input) in &changes {
        lab.succeed(name, input.clone());
        assert_ne!(states(&lab), seen[seen.len() - 1], "{name}");
        seen.push(states(&lab));
    }
    let last = seen.len() - 1;
    for steps in (0..last).rev() {
        let answer = lab.succeed("undo", json!({"project": id}));
        assert!(answer.text.starts_with("Undone: "), "{}", answer.text);
        assert_eq!(states(&lab), seen[steps]);
    }
    lab.succeed("undo", json!({"project": id, "steps": last, "redo": true}));
    assert_eq!(states(&lab), seen[last]);
    lab.succeed("undo", json!({"project": id, "steps": 3}));
    assert_eq!(states(&lab), seen[last - 3]);
    // A new change drops what had been undone.
    lab.succeed("change_settings", json!({"project": id, "height_mm": 100}));
    let text = lab.refuse("undo", json!({"project": id, "redo": true}));
    assert_eq!(text, "There is nothing to bring back.");
    // A second look at the same place: the photo that was dropped isn't mixed up with a new one.
    lab.succeed("add_files", json!({"project": id, "files": [lab.cut_out()]}));
    assert!(matches!(&states(&lab).cut_outs["photo-3"], CutOut::File(name) if name.starts_with("photo-3-")));
}

/// A person brings back an older copy of `project.json`, as the app advises for a damaged one, and goes on with it.
#[test]
fn an_older_copy_mixes_nothing_up() {
    let lab = Lab::new();
    let id = lab.project();
    let copy = || fs::read_to_string(lab.file(&id, "project.json")).unwrap();
    let add = |model, photo| lab.succeed("add_files", json!({"project": id, "files": [model, photo]}));
    let older = copy();
    let before = add(lab.model_of(15.0), lab.cut_out());
    let newer = copy();

    spoil(&lab, &id, &older);
    let after = add(lab.model_of(25.0), lab.picture(80, "glass.png", |_, _| 100));
    assert!(after.text.contains("added model-2, photo-2"), "the same ids as before: {}", after.text);
    assert_eq!(after.data["print_check"]["size_with_base_mm"][0], 45.0);
    assert!(after.text.contains("the cut-out of photo-2 shows no subject"), "{}", after.text);

    // The files of the newer copy are still there, too.
    spoil(&lab, &id, &newer);
    fs::remove_dir_all(lab.file(&id, "cache")).unwrap();
    let lab = lab.restart();
    assert_eq!(lab.succeed("check_print", json!({"project": id})).data, before.data);
}

#[test]
fn the_same_settings_again_are_no_change() {
    let lab = Lab::new();
    let id = lab.project();
    let answer = lab.succeed("change_settings", json!({"project": id, "height_mm": 70}));
    assert!(answer.text.starts_with("Everything was already like that."), "{}", answer.text);
    assert_eq!(lab.engine.load(&id).unwrap().history.len(), 2);
}

#[test]
fn refuses_values_that_make_no_sense() {
    let lab = Lab::new();
    let id = lab.project();
    for (name, input, reason) in [
        ("change_settings", json!({"height_mm": 700}), "between 5 and 300 mm, not 700"),
        ("change_settings", json!({"turn": 1e9}), "between -360 and 360 degrees"),
        ("change_settings", json!({"model": "model-9"}), "Its models: model-1."),
        ("change_settings", json!({}), "Name what to change"),
        ("set_base", json!({"height_mm": 0}), "between 1 and 50 mm"),
        (
            "set_base",
            json!({"sink_mm": 5}),
            "depth of the figure in the base has to be between 0.3 and 3.5 mm",
        ),
        ("set_base", json!({"name": "Luna\nBello"}), "one line"),
        ("set_base", json!({"name": "Luna 🐶"}), "The typeface lacks \"🐶\""),
        ("set_base", json!({"name": "Luna", "shape": "none"}), "A name needs a base."),
        ("repair", json!({"action": "smooth"}), "Say where"),
        ("repair", json!({"action": "remove", "at": [500, 0, 20]}), "[500, 0, 20] is not on the figure"),
        (
            "repair",
            json!({"action": "smooth", "at": [0, 0, 40]}),
            "needs radius_mm, between 0.5 mm and 35 mm",
        ),
        (
            "repair",
            json!({"action": "smooth", "at": [0, 0, 40], "radius_mm": 5, "strength": 2}),
            "between 0 and 1",
        ),
        (
            "repair",
            json!({"action": "thicken", "at": [0, 0, 40], "radius_mm": 5, "amount_mm": 50}),
            "between 0.1 mm and 5 mm",
        ),
        ("undo", json!({"steps": 0}), "at least 1"),
        ("undo", json!({"steps": 7}), "Only one change"),
        (
            "look",
            json!({"close_up": {"at": [0, 0, 500], "radius_mm": 5}}),
            "[0, 0, 500] is not on the figure",
        ),
    ] {
        let mut input = input;
        input["project"] = id.clone().into();
        let text = lab.refuse(name, input);
        assert!(text.contains(reason), "{text}");
    }
    assert_eq!(lab.engine.load(&id).unwrap().history.len(), 2, "nothing was changed");
}

#[test]
fn a_name_goes_with_its_base() {
    let lab = Lab::new();
    let id = lab.project();
    lab.succeed("set_base", json!({"project": id, "name": " Luna "}));
    assert_eq!(lab.recipe(&id).base.name, "Luna");
    let answer = lab.succeed("set_base", json!({"project": id, "shape": "none"}));
    assert!(answer.text.contains("1 cm³ in a box of 40 x 24 x 70 mm."), "{}", answer.text);
    assert!(!answer.text.contains("Luna"), "{}", answer.text);
    // It waits for the next base.
    lab.succeed("set_base", json!({"project": id, "shape": "round"}));
    assert_eq!(lab.recipe(&id).base.name, "Luna");
}

#[test]
fn only_real_changes_are_told() {
    let lab = Lab::new();
    let id = lab.project();
    let done = |name, input| {
        let answer = lab.succeed(name, input);
        answer.text.lines().next().unwrap().to_owned()
    };
    let base = json!({"project": id, "shape": "oval", "name": "Luna", "height_mm": 4});
    assert_eq!(done("set_base", base.clone()), "Done: wrote \"Luna\" on the base.");
    assert_eq!(done("set_base", base), "Everything was already like that.");
    let settings = json!({"project": id, "model": "model-1", "height_mm": 70, "turn": 20, "level": true});
    assert_eq!(done("change_settings", settings), "Done: turned the figure to 20°.");
    for name in ["set_base", "change_settings"] {
        assert!(lab.refuse(name, json!({"project": id})).starts_with("Name what to change: "));
    }
}

#[test]
fn never_overwrites_a_damaged_or_newer_project() {
    let lab = Lab::new();
    let id = lab.project();
    let good = fs::read_to_string(lab.file(&id, "project.json")).unwrap();
    let mut elsewhere: Value = serde_json::from_str(&good).unwrap();
    elsewhere["position"] = 7.into();
    let newer = r#"{"format": 6, "name": {"en": "Luna"}, "layers": []}"#;
    for (text, reason) in [
        (&good[..good.len() / 2], "is damaged"),
        ("", "is damaged"),
        (&elsewhere.to_string(), "is damaged (the history has no entry 7)"),
        (newer, "written by a newer version"),
    ] {
        spoil(&lab, &id, text);
        for (name, input) in [
            ("get_project", json!({"project": id})),
            ("change_settings", json!({"project": id, "height_mm": 80})),
            ("undo", json!({"project": id})),
            ("delete_project", json!({"project": id})),
        ] {
            let answer = lab.refuse(name, input);
            assert!(answer.contains(reason), "{answer}");
        }
        let list = lab.succeed("list_projects", json!({}));
        assert!(list.text.contains(reason), "{}", list.text);
        assert_eq!(fs::read_to_string(lab.file(&id, "project.json")).unwrap(), text);
    }
    // Bringing back the old file is all it takes.
    spoil(&lab, &id, &good);
    lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    assert_eq!(Project::load(&lab.engine.folder(&id)).unwrap().history.len(), 3);
}
