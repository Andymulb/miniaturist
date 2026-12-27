//! Colours from the photo that a 3D model was made from. The helper is the one of the drafts.

use miniaturist_compare::Verdict;

use super::{
    colours::{BLUE, RED, colours_in, exported, is_near, painted_block},
    *,
};
use crate::{operations::Language, words::Captions};

/// Lets the helper make a block, and colours for it: red on one half and blue on the other, or the other way around.
fn paint(lab: &Lab, is_swapped: bool) {
    let mut mesh = painted_block();
    if is_swapped {
        mesh.colors.iter_mut().for_each(|color| *color = if *color == RED { BLUE } else { RED });
    }
    let write =
        |name, mesh: &Mesh| files::write_ply(mesh, File::create(lab.helper_file(name)).unwrap()).unwrap();
    write("coloured.ply", &mesh);
    mesh.colors.clear();
    write("shape.ply", &mesh);
}

/// A project for a print service, with drafts of a block. Returns its id.
fn with_drafts(lab: &Lab) -> String {
    paint(lab, false);
    let id = lab.photo_project();
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    lab.succeed("make_drafts", json!({"project": id}));
    id
}

fn facts(lab: &Lab, id: &str) -> Value {
    lab.succeed("get_project", json!({"project": id})).data
}

/// Files with colours in the project.
fn attempts(lab: &Lab, id: &str) -> Vec<Vec<u8>> {
    let files = fs::read_dir(lab.file(id, "models")).unwrap().flatten().map(|file| file.path());
    let mut files: Vec<_> = files.filter(|file| file.to_string_lossy().contains(".colours-")).collect();
    files.sort();
    files.iter().map(|file| fs::read(file).unwrap()).collect()
}

#[test]
fn a_draft_is_finished_with_colours() {
    let lab = Lab::new();
    let id = with_drafts(&lab);
    let finish = |draft: &str| json!({"project": id, "draft": draft, "colours": true});
    let answer = lab.succeed("finish_draft", finish("1"));
    assert!(
        answer.text.starts_with(
            "Done: made the 3D model from draft 1 of photo-1.\nDone: gave the figure the colours from the photo."
        ),
        "{}",
        answer.text
    );
    // From straight ahead, the camera sees one of the four sides and nothing of the top.
    let guess = "The photo shows 28 % of the figure, and the colours there are matched to it. The other colours are a \
                 guess, and no shade is exact.";
    assert!(answer.text.contains(guess), "{}", answer.text);
    assert_eq!(answer.pictures.len(), 1);
    assert_eq!(lab.tasks()[3..], ["finish", "colour"]);
    assert_eq!(attempts(&lab, &id), [painted_block().colors.concat()]);

    let known = facts(&lab, &id);
    let (chosen, colours) = (&known["chosen_colours"]["figure"], &known["colours"]);
    assert_eq!(
        (chosen, &colours["all_from"], &colours["to_make"]),
        (&json!({"photo": 0}), &json!("photo"), &json!(false))
    );
    assert_eq!(colours["from_photo"]["photo"], "photo-1");
    assert_eq!(colours["from_photo"]["shows"], 0.284);
    assert_eq!(colours["from_photo"]["is_matched"], true);
    // The picture for approval says it where it is so.
    let project = lab.load(&id);
    let known = lab.engine.known(&id, &project).unwrap();
    let sides = |language| Captions::of(&known, &project, language).sides;
    let behind = ["Back left, colours guessed", "Back right, colours guessed"];
    assert_eq!(sides(Language::En), ["Front left", "Front right", behind[0], behind[1]]);
    assert_eq!(sides(Language::De)[2], "Hinten links, Farben geraten");
    let answer = lab.succeed("export", json!({"project": id}));
    assert!(answer.text.contains(&format!("\nColours from the photo: {guess}")), "{}", answer.text);
    let counts = colours_in(&exported(&answer)[0]);
    for wanted in [RED, BLUE] {
        let near: usize = counts.iter().filter(|(colour, _)| is_near(*colour, wanted)).map(|it| it.1).sum();
        // The two triangles of that side. Between the sides, one colour turns into the other.
        assert_eq!(near, 2, "{counts:?}");
    }

    // One step back, and the figure is there without them. They stay, so nobody has to make them again.
    lab.succeed("undo", json!({"project": id}));
    let known = facts(&lab, &id);
    assert_eq!(
        (&known["chosen_colours"]["figure"], &known["colours"]["full"]),
        (&json!("one"), &Value::Null)
    );
    assert_eq!(
        (&known["colours"]["from_photo"], &known["colours"]["to_make"]),
        (&Value::Null, &json!(false))
    );
    lab.succeed("finish_draft", finish("1"));
    lab.succeed("set_colours", json!({"project": id, "figure": "one"}));
    lab.succeed("set_colours", json!({"project": id, "figure": "photo"}));
    assert_eq!(lab.tasks().len(), 5);
    assert!(facts(&lab, &id)["colours"]["full"].is_object());

    // Whoever leaves them out gets none, and the person's choice is remembered.
    assert!(lab.engine.ai_model().with_colours);
    lab.run_for(&Caller::agent("Codex"), "finish_draft", json!({"project": id, "draft": "2"}), PATIENCE);
    assert_eq!(facts(&lab, &id)["chosen_colours"]["figure"], "one");
    assert!(lab.engine.ai_model().with_colours);
    lab.succeed("finish_draft", json!({"project": id, "draft": "3"}));
    assert!(!lab.engine.ai_model().with_colours && lab.engine.ai_model().colour_seconds.is_some());
    assert!(!lab.is_at_work());
}

#[test]
fn an_older_model_gets_its_colours_later_and_then_others() {
    let lab = Lab::new();
    let id = with_drafts(&lab);
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    let known = facts(&lab, &id);
    assert_eq!(
        (&known["colours"]["all_from"], &known["colours"]["to_make"]),
        (&json!("photo"), &json!(true))
    );
    let made = lock(&lab.workshop.made).len();
    let first = lab.succeed("set_colours", json!({"project": id, "figure": "photo", "base": "white"}));
    assert!(
        first.text.starts_with("Done: gave the figure the colours from the photo, chose white for the base.")
    );
    paint(&lab, true);
    let other = lab.succeed("set_colours", json!({"project": id, "other_try": true}));
    assert!(other.text.starts_with("Done: gave the figure other colours from the photo."), "{}", other.text);
    assert_eq!(lock(&lab.workshop.made).len(), made, "the figure keeps its shape");
    assert_ne!(first.data["colours"]["id"], other.data["colours"]["id"]);
    let chosen = || facts(&lab, &id)["chosen_colours"]["figure"].clone();
    assert_eq!(chosen(), json!({"photo": 1}));
    let files = attempts(&lab, &id);
    assert!(files.len() == 2 && files[0] != files[1]);

    // Undo and redo go from one to the other.
    lab.succeed("undo", json!({"project": id}));
    assert_eq!(chosen(), json!({"photo": 0}));
    lab.succeed("undo", json!({"project": id, "redo": true}));
    assert_eq!(chosen(), json!({"photo": 1}));
    // Another height keeps them, and one colour is only a tap away.
    lab.succeed("change_settings", json!({"project": id, "height_mm": 90}));
    let answer = lab.succeed("repair", json!({"project": id, "action": "fix"}));
    assert!(answer.data["colours"]["full"].is_object());
    assert!(answer.text.contains("Look at the eyes too, and at the colours on the sides"), "{}", answer.text);

    // A file that is gone has a way out.
    let model = lab.load(&id).model().unwrap().colours_file(1);
    fs::remove_file(lab.file(&id, "models").join(model)).unwrap();
    let lab = lab.restart();
    let text = lab.refuse("look", json!({"project": id}));
    assert!(text.contains("set_colours(other_try=true) makes new ones"), "{text}");
    lab.succeed("set_colours", json!({"project": id, "figure": "photo"}));
    assert_eq!(facts(&lab, &id)["chosen_colours"]["figure"], json!({"photo": 0}));
}

#[test]
fn a_figure_stays_when_its_colours_dont_work_out() {
    let lab = Lab::new();
    let id = with_drafts(&lab);
    let finish = json!({"project": id, "draft": "1", "colours": true});
    // Nothing that can be read comes out of it.
    fs::write(lab.helper_file("coloured.ply"), "nothing").unwrap();
    let answer = lab.run("finish_draft", finish.clone());
    assert_eq!((answer.failed, &answer.data["refusal"]), (true, &json!("no_colours")));
    assert!(answer.text.starts_with("Done: made the 3D model from draft 1 of photo-1."), "{}", answer.text);
    assert!(answer.text.contains("The figure is there, but without the colours from the photo."));
    let known = facts(&lab, &id);
    assert!(known["figure"].is_string() && known["chosen_colours"]["figure"] == "one");
    assert!(attempts(&lab, &id).is_empty() && !lab.is_at_work());

    // The same if somebody stops it.
    paint(&lab, false);
    lab.tell_helper("slow", "");
    let work = lab.run_for(&Caller::Person, "finish_draft", finish, Duration::ZERO).work.unwrap();
    until(|| lab.engine.works.now().first().is_some_and(|work| work.progress.is_some()));
    let now = json!(lab.engine.works.now()[0]);
    assert_eq!(now["is_beside"], true);
    assert_eq!((&now["doing"], &now["progress"]["draft"]), (&json!("making_colours"), &Value::Null));
    let waiting = lab.run_for(&Caller::Person, "wait", json!({"work": work}), Duration::ZERO);
    assert!(waiting.text.contains("making the colours from the photo, 25 % done"), "{}", waiting.text);
    // Everything else can be done meanwhile.
    lab.succeed("change_settings", json!({"project": id, "height_mm": 90}));
    lab.succeed("cancel", json!({"work": work}));
    until(|| !lab.is_at_work());
    assert_eq!(lab.why("wait", json!({"work": work})), "stopped");
    assert_eq!(facts(&lab, &id)["chosen_colours"]["figure"], "one");

    // Another 3D model comes into use, or none.
    let colour = || {
        let input = json!({"project": id, "figure": "photo"});
        let work = lab.run_for(&Caller::Person, "set_colours", input, Duration::ZERO).work.unwrap();
        until(|| lab.engine.works.now().first().is_some_and(|work| work.progress.is_some()));
        work
    };
    let work = colour();
    lab.succeed("undo", json!({"project": id, "steps": 2}));
    assert_eq!(lab.why("wait", json!({"work": work})), "changed");
    lab.succeed("undo", json!({"project": id, "steps": 2, "redo": true}));
    let work = colour();
    let other = json!({"project": id, "draft": "2"});
    let other = lab.run_for(&Caller::Person, "finish_draft", other, Duration::ZERO).work.unwrap();
    let stopped = lab.run("wait", json!({"work": work}));
    assert_eq!(stopped.text, "Draft 2 was chosen, so the colours of the other 3D model aren't needed.");
    lab.let_helper("slow");
    lab.succeed("wait", json!({"work": other}));
}

#[test]
fn a_person_agrees_once_before_the_colours_are_loaded() {
    let lab = Lab::new();
    lab.engine.address.set("http://127.0.0.1:4747".into()).unwrap();
    let id = with_drafts(&lab);
    let palette = lab.helper_file("model/palette");
    fs::remove_file(&palette).unwrap();
    let known = lab.engine.ai_model();
    assert_eq!((known.to_load_bytes, known.colours_to_load_bytes), (0, 3));

    let agent = Caller::agent("Codex");
    let finish = |draft: &str| json!({"project": id, "draft": draft, "colours": true});
    let answer = lab.run_for(&agent, "finish_draft", finish("1"), PATIENCE);
    // The part by Meta is there already.
    assert!(
        answer.text.contains("a further part of its AI model. It is loaded only once"),
        "{}",
        answer.text
    );
    assert!(!answer.text.contains("Meta"), "{}", answer.text);
    let asks = &json!(lab.engine.works.now()[0])["asks"];
    assert_eq!((&asks["load_bytes"], &asks["with_licence"]), (&json!(3), &json!(false)));
    let work = answer.work.unwrap();
    assert!(lab.engine.works.click(&work, true));
    assert!(!lab.run_for(&agent, "wait", json!({"work": work}), PATIENCE).failed);
    // The figure comes before the download.
    assert_eq!(lab.tasks()[3..], ["finish", "load", "colour"]);
    assert!(palette.is_file());

    // Without colours, nobody has to load anything. Later, it needs a click again.
    fs::remove_file(&palette).unwrap();
    let plain = json!({"project": id, "draft": "2"});
    assert!(!lab.run_for(&agent, "finish_draft", plain, PATIENCE).failed);
    let colour = json!({"project": id, "figure": "photo"});
    let work = lab.run_for(&agent, "set_colours", colour.clone(), PATIENCE).work.unwrap();
    assert!(lab.engine.works.click(&work, false));
    assert!(lab.run_for(&agent, "wait", json!({"work": work}), PATIENCE).failed);
    lab.engine.set_full_control(true).unwrap();
    let answer = lab.run_for(&agent, "set_colours", colour, PATIENCE);
    assert!(!answer.failed && answer.work.is_none(), "{answer:?}");

    // An agent's question alone doesn't stop what a person is waiting for.
    lab.engine.set_full_control(false).unwrap();
    lab.tell_helper("slow", "");
    let other = json!({"project": id, "other_try": true});
    let colouring = lab.run_for(&Caller::Person, "set_colours", other, Duration::ZERO).work.unwrap();
    until(|| lab.engine.works.now().first().is_some_and(|work| work.progress.is_some()));
    fs::remove_file(&palette).unwrap();
    let asking = lab.run_for(&agent, "finish_draft", finish("3"), PATIENCE).work.unwrap();
    assert!(lab.engine.works.click(&asking, false));
    assert!(lab.run_for(&agent, "wait", json!({"work": asking}), PATIENCE).failed);
    lab.let_helper("slow");
    lab.succeed("wait", json!({"work": colouring}));
    fs::write(&palette, "").unwrap();
    lab.engine.set_full_control(true).unwrap();

    // If both parts are missing, they are loaded in one go.
    fs::remove_file(&palette).unwrap();
    fs::remove_file(lab.helper_file("model/network")).unwrap();
    lab.succeed("finish_draft", finish("3"));
    assert_eq!(lab.tasks()[10..], ["load", "finish", "colour"]);
    let request = fs::read_to_string(lab.helper_file("requests")).unwrap();
    assert!(
        request.lines().nth(10).unwrap().contains(r#"{"load":{"files":["network","palette"]}}"#),
        "{request}"
    );
}

#[test]
fn only_a_model_from_a_photo_gets_its_colours() {
    let lab = Lab::new();
    let id = lab.project();
    let text = lab.refuse("set_colours", json!({"project": id, "figure": "photo"}));
    assert_eq!(text, "Only 3D models that were made here from a photo can get its colours.");
    assert_eq!(facts(&lab, &id)["colours"]["all_from"], Value::Null);
    let text = lab.refuse("set_colours", json!({"project": id, "figure": "one", "other_try": true}));
    assert!(text.contains("other_try makes new colours from the photo"), "{text}");

    let id = with_drafts(&lab);
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    // Whatever else is wrong shows before the minutes that it takes.
    lab.refuse("set_colours", json!({"project": id, "figure": "photo", "base": "sparkling"}));
    lab.refuse("set_colours", json!({"project": id, "figure": "photo", "filaments": ["brown"]}));
    assert!(!lab.tasks().contains(&"colour".into()));
}

#[test]
fn a_figure_in_all_colours_gets_brighter() {
    let lab = Lab::new();
    let id = with_drafts(&lab);
    let set = |input: Value| {
        let mut input = input;
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    let refuse = |input: Value| {
        let mut input = input;
        input["project"] = json!(id);
        lab.refuse("set_colours", input)
    };
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    assert!(refuse(json!({"brightness": 1.5})).starts_with("Only a figure in all colours"));
    set(json!({"figure": "photo"}));
    let reddest = |answer: &Answer| {
        let counts = colours_in(&exported(answer)[0]);
        *counts.keys().max_by_key(|colour| i32::from(colour[0]) - i32::from(colour[2])).unwrap()
    };
    let export = || lab.succeed("export", json!({"project": id}));
    let before = reddest(&export());

    let answer = set(json!({"brightness": 0.8}));
    assert!(answer.text.starts_with("Done: set the brightness to 0.8."), "{}", answer.text);
    assert!(answer.text.contains(" Brightness: 0.8. The photo shows"), "{}", answer.text);
    let darker = reddest(&export());
    assert!(darker[0] < before[0] && darker[0] > before[0] / 2, "{before:?} became {darker:?}");
    let text = refuse(json!({"brightness": 4.0}));
    assert_eq!(text, "brightness has to be between 0.7 and 3, not 4.");

    // Always from the colours that the figure has by itself.
    set(json!({"brightness": 1.5}));
    set(json!({"brightness": 1.0}));
    assert_eq!(facts(&lab, &id)["chosen_colours"]["brightness"], Value::Null);
    let history = facts(&lab, &id)["history"].clone();
    assert_eq!(
        history.as_array().unwrap().last().unwrap()["changed"],
        json!({"colours": {"brightness": 1.0}})
    );
    assert_eq!(reddest(&export()), before);
    set(json!({"brightness": 1.2}));
    // The brightness belongs to these colours.
    set(json!({"other_try": true}));
    assert_eq!(facts(&lab, &id)["chosen_colours"]["brightness"], Value::Null);
}

#[test]
fn an_unclear_photo_makes_all_colours_a_guess() {
    let lab = Lab::new();
    *lock(&lab.workshop.verdict) = Some(Verdict::NoFit);
    let id = with_drafts(&lab);
    let answer = lab.succeed("finish_draft", json!({"project": id, "draft": "1", "colours": true}));
    let guess = "So all colours are a guess, and they can be too dark.";
    assert!(answer.text.contains(guess), "{}", answer.text);
    assert_eq!(
        answer.data["colours"]["from_photo"],
        json!({"photo": "photo-1", "shows": null, "from": null, "is_matched": false})
    );
}

#[test]
fn colours_that_are_too_dark_get_the_tone_of_the_photo() {
    // As dark and as red as AI models make some brown animals, and the brown of the photo.
    const DARK: [u8; 3] = [84, 48, 36];
    const IN_PHOTO: [u8; 3] = [120, 90, 60];
    let lab = Lab::new();
    let id = with_drafts(&lab);
    let mut mesh = painted_block();
    mesh.colors.fill(DARK);
    files::write_ply(&mesh, File::create(lab.helper_file("coloured.ply")).unwrap()).unwrap();
    lab.succeed("finish_draft", json!({"project": id, "draft": "1", "colours": true}));
    let colour = |lab: &Lab| {
        let counts = colours_in(&exported(&lab.succeed("export", json!({"project": id})))[0]);
        // Without the white base.
        let of_figure = counts.keys().find(|colour| colour[2] < 200);
        <[u8; 3]>::try_from(&of_figure.unwrap()[..3]).unwrap()
    };
    let toned = colour(&lab);
    assert!(toned.iter().zip(IN_PHOTO).all(|(one, other)| one.abs_diff(other) < 12), "{toned:?}");
    // The model keeps its own, so that nothing is ever corrected twice.
    assert_eq!(attempts(&lab, &id), [mesh.colors.concat()]);

    // The filaments that the app chooses follow it.
    lab.succeed("change_settings", json!({"project": id, "method": "filament-0.4"}));
    let filament = || facts(&lab, &id)["colours"]["filaments"][0]["colour"]["name"].clone();
    assert_eq!(filament(), "brown");

    // Without the photo's side, they stay those of the AI model. Each print method looks for it on its own figure.
    *lock(&lab.workshop.verdict) = Some(Verdict::NoFit);
    lab.succeed("change_settings", json!({"project": id, "method": "filament-0.2"}));
    assert_eq!(filament(), "dark_brown");
    fs::remove_dir_all(lab.file(&id, "cache")).unwrap();
    let lab = lab.restart();
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    assert_eq!(colour(&lab), DARK);
    assert_eq!(facts(&lab, &id)["colours"]["from_photo"]["is_matched"], false);
}

#[test]
fn full_colour_makes_the_colours_from_the_photo_first() {
    let lab = Lab::new();
    let id = with_drafts(&lab);
    lab.succeed("change_settings", json!({"project": id, "method": "filament-0.2"}));
    lab.succeed("finish_draft", json!({"project": id, "draft": "1"}));
    assert_eq!(attempts(&lab, &id).len(), 0);
    lab.succeed("set_colours", json!({"project": id, "figure": "photo", "full": true}));
    let known = facts(&lab, &id);
    assert!(known["colours"]["full"].is_object() && attempts(&lab, &id).len() == 1, "{known}");
    lab.succeed("undo", json!({"project": id}));
    let known = facts(&lab, &id);
    assert_eq!(
        (&known["chosen_colours"]["figure"], &known["recipe"]["method"]),
        (&json!("one"), &json!("filament-0.2"))
    );
}

#[test]
fn only_the_photo_and_the_model_make_the_tone() {
    let lab = Lab::new();
    // Light and dark, and in the photo lighter upwards and to the right. The outline is soft on the left, with a lot of the
    // meadow in it.
    let photo = lab.folder.path().join("luna.png");
    let colour = |x: u32, y: u32| match (x, y) {
        (20..36, 10..70) => Rgba([40, 220, 40, 200]),
        (36..60, 10..70) => Rgba([110 + x as u8, 70 + x as u8 - y as u8, 60, 255]),
        _ => Rgba([0; 4]),
    };
    RgbaImage::from_fn(80, 80, colour).save(&photo).unwrap();
    let answer =
        lab.succeed("create_project", json!({"name": "Luna", "files": [photo], "method": "print-service"}));
    let id = answer.data["project"].as_str().unwrap().to_owned();
    paint(&lab, false);
    let mut mesh = painted_block();
    mesh.colors
        .iter_mut()
        .for_each(|color| *color = if *color == RED { [72, 40, 30] } else { [130, 84, 70] });
    files::write_ply(&mesh, File::create(lab.helper_file("coloured.ply")).unwrap()).unwrap();
    lab.succeed("make_drafts", json!({"project": id}));
    lab.succeed("finish_draft", json!({"project": id, "draft": "1", "colours": true}));

    // What was measured is kept, so that nobody has to measure it again.
    let kept = |lab: &Lab| {
        let files = fs::read_dir(lab.file(&id, "cache")).unwrap().flatten().map(|file| file.path());
        files.filter(|file| file.to_string_lossy().contains("/tone-")).collect::<Vec<_>>()
    };
    let read = |lab: &Lab| {
        let [file] = &kept(lab)[..] else { panic!("{:?}", kept(lab)) };
        fs::read_to_string(file).unwrap()
    };
    let tone = read(&lab);
    let shades = serde_json::from_str::<Value>(&tone).unwrap()["shades"].as_array().unwrap().clone();
    let greener = |shade: &Value| shade["shift"][1].as_f64().unwrap() < -5.0;
    assert!(shades.len() > 1 && !shades.iter().any(greener), "{tone}");
    let lab = lab.restart();
    assert!(lab.engine.known(&id, &lab.load(&id)).unwrap().shown.is_some_and(|shown| shown.has_its_tone));

    // Another photo, from the other side, tells nothing about it.
    *lock(&lab.workshop.side) = 180.0;
    lab.succeed("add_files", json!({"project": id, "files": [lab.cut_out_of(80, "back.png")]}));
    fs::remove_file(&kept(&lab)[0]).unwrap();
    let lab = lab.restart();
    lab.succeed("look", json!({"project": id}));
    assert_eq!(read(&lab), tone);

    // Nor does another height or a repair, or when it is measured.
    *lock(&lab.workshop.side) = 0.0;
    lab.succeed("change_settings", json!({"project": id, "height_mm": 90}));
    lab.succeed("repair", json!({"project": id, "action": "fix"}));
    fs::remove_dir_all(lab.file(&id, "cache")).unwrap();
    let lab = lab.restart();
    lab.succeed("look", json!({"project": id}));
    assert_eq!(read(&lab), tone);
}
