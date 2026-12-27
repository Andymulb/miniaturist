//! The colours of figure, base and name.

use zip::ZipArchive;

use super::{
    door::stop,
    served::{Served, serve},
    *,
};
use crate::project::Project;

const WHITE: &str = "#F0EEE8";
const BLACK: &str = "#262626";

/// A project whose figure has a name on its base.
fn named(lab: &Lab) -> String {
    let id = lab.project();
    lab.succeed("set_base", json!({"project": id, "name": "Luna"}));
    id
}

/// The contents of the last exported files: 3MF, STL and picture for approval.
pub(super) fn exported(answer: &Answer) -> [Vec<u8>; 3] {
    [0, 1, 2].map(|i| fs::read(answer.data["files"][i].as_str().unwrap()).unwrap())
}

/// The model in a 3MF file.
fn model_in(three_mf: &[u8]) -> String {
    let mut archive = ZipArchive::new(std::io::Cursor::new(three_mf)).unwrap();
    std::io::read_to_string(archive.by_name("3D/3dmodel.model").unwrap()).unwrap()
}

#[test]
fn a_name_gets_a_colour_without_another_figure() {
    let lab = Lab::new();
    let id = named(&lab);
    let before = lab.succeed("check_print", json!({"project": id}));
    let made = lock(&lab.workshop.made).len();
    let any = json!([{"colour": null, "shown": "#B9BDC0", "share": 1.0}]);
    let colours = &before.data["colours"];
    assert_eq!((&colours["filaments"], &colours["cost"]), (&any, &Value::Null));
    assert_eq!(colours["figure"], json!([1]));
    assert_eq!([&colours["base"], &colours["name"]], [1, 1]);
    assert!(!before.text.contains("Colours"), "{}", before.text);

    let answer = lab.succeed("set_colours", json!({"project": id, "name": "Black"}));
    assert_eq!(lock(&lab.workshop.made).len(), made, "the shape stays");
    assert_eq!(answer.data["figure"], before.data["figure"]);
    let colours = &answer.data["colours"];
    assert_ne!(colours["id"], before.data["colours"]["id"]);
    assert_eq!(colours["figure"], json!([1]));
    assert_eq!([&colours["base"], &colours["name"]], [1, 2]);
    let black = json!({"colour": BLACK, "name": "black", "number": 1});
    assert_eq!(colours["filaments"][1]["colour"], black);
    // 20 x 3 x 0.8 mm, four layers.
    assert_eq!(colours["cost"], json!({"changes": 4, "minutes": 10}));
    let share = |i: usize| colours["filaments"][i]["share"].as_f64().unwrap();
    assert!((share(0) + share(1) - 1.0).abs() < 0.002 && share(1) < 0.05, "{colours}");
    assert!(answer.text.starts_with("Done: chose black for the name."), "{}", answer.text);
    let told = "Colours: 1 any colour for the figure and base, 2 black for the name. About 4 filament changes: roughly \
                10 minutes more.";
    assert!(answer.text.contains(told), "{}", answer.text);
    assert_eq!(answer.pictures.len(), 1);

    let project = lab.succeed("get_project", json!({"project": id}));
    assert_eq!(&project.data["colours"], colours);
    let chosen = json!({"figure": "one", "filaments": null, "base": null, "name": BLACK});
    assert_eq!(project.data["chosen_colours"], chosen);

    // Without its name, the figure needs no second filament. The choice stays for another name.
    let bare = lab.succeed("set_base", json!({"project": id, "name": ""}));
    assert_eq!((&bare.data["colours"]["filaments"], &bare.data["colours"]["name"]), (&any, &Value::Null));
    let again = lab.succeed("set_base", json!({"project": id, "name": "Rex"}));
    assert_eq!(again.data["colours"]["name"], 2);
    // The id stands for the colours of one figure, not for the choice.
    assert_ne!(again.data["colours"]["id"], answer.data["colours"]["id"]);
}

#[test]
fn every_choice_can_be_undone_and_brought_back() {
    let lab = Lab::new();
    let id = named(&lab);
    let chosen = || lab.succeed("get_project", json!({"project": id})).data["chosen_colours"].clone();
    let changed = || {
        let project = lab.succeed("get_project", json!({"project": id}));
        project.data["history"].as_array().unwrap().last().unwrap()["changed"]["colours"].clone()
    };
    let white = json!({"colour": WHITE, "name": "white", "number": 1});
    let own = json!({"colour": "#855630", "name": "brown", "number": 1});
    let steps = [
        (
            json!({"filaments": ["#855630"]}),
            json!({"filaments": [own]}),
            "chose brown (#855630) for the figure",
        ),
        (json!({"base": "white"}), json!({"base": white}), "chose white for the base"),
        (json!({"name": "White"}), json!({"name": white}), "chose white for the name"),
        (json!({"base": "automatic"}), json!({"base": null}), "made the colour of the base automatic"),
        (json!({"filaments": []}), json!({"filaments": null}), "left the colour of the figure open"),
    ];
    let mut states = vec![chosen()];
    for (mut input, fact, what) in steps {
        input["project"] = json!(id);
        let answer = lab.succeed("set_colours", input);
        assert!(answer.text.starts_with(&format!("Done: {what}.")), "{}", answer.text);
        assert_eq!(changed(), fact);
        states.push(chosen());
    }
    for state in states.iter().rev().skip(1) {
        lab.succeed("undo", json!({"project": id}));
        assert_eq!(chosen(), *state);
    }
    for state in &states[1..] {
        lab.succeed("undo", json!({"project": id, "redo": true}));
        assert_eq!(chosen(), *state);
    }
    let again = lab.succeed("set_colours", json!({"project": id, "name": "white"}));
    assert!(again.text.starts_with("Everything was already like that."), "{}", again.text);
}

#[test]
fn only_several_colours_make_other_files() {
    let lab = Lab::new();
    let id = named(&lab);
    let export = || lab.succeed("export", json!({"project": id}));
    let plain = export();
    assert!(!plain.text.contains("Colour"), "{}", plain.text);
    let [three_mf, stl, png] = exported(&plain);

    // One filament for everything: only the list and the picture show it.
    lab.succeed("set_colours", json!({"project": id, "filaments": ["black"], "name": "black"}));
    let black = export();
    let [same_3mf, same_stl, other_png] = exported(&black);
    assert!(same_3mf == three_mf && same_stl == stl && other_png != png);

    lab.succeed("set_colours", json!({"project": id, "filaments": [], "base": "white"}));
    let several = export();
    assert!(several.text.contains("\nColours: 1 any colour, 2 white, 3 black\n"), "{}", several.text);
    let [coloured, same_stl, _] = exported(&several);
    assert!(same_stl == stl);
    let (model, before) = (model_in(&coloured), model_in(&three_mf));
    assert!(model.contains("Colours: 1 any colour, 2 white, 3 black"), "{model}");
    for colour in ["#B9BDC0", WHITE, BLACK] {
        assert!(model.contains(&format!("color=\"{colour}")), "{colour}: {model}");
    }
    assert!(model.contains("slic3rpe:mmu_segmentation=\"0C\"") && !model.contains("paint_color"));
    let count = |model: &str| model.matches("<triangle ").count();
    assert_eq!(count(&model), count(&before));
}

/// The files in a ZIP with their names.
fn in_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let file = |index| {
        let (mut file, mut bytes) = (archive.by_index(index).unwrap(), Vec::new());
        std::io::Read::read_to_end(&mut file, &mut bytes).unwrap();
        (file.name().unwrap().into_owned(), bytes)
    };
    (0..3).map(file).collect()
}

/// How many triangles of a ZIP have each colour in their middle.
pub(super) fn colours_in(bytes: &[u8]) -> std::collections::BTreeMap<[u8; 3], usize> {
    let files = in_zip(bytes);
    let picture = image::load_from_memory(&files[2].1).unwrap().into_rgb8();
    let places: Vec<f32> = (str::from_utf8(&files[0].1).unwrap().lines())
        .filter_map(|line| line.strip_prefix("vt "))
        .flat_map(|line| line.split(' ').map(|number| number.parse::<f32>().unwrap()))
        .collect();
    let mut counts = std::collections::BTreeMap::new();
    for [ax, ay, bx, by, cx, cy] in places.as_chunks().0 {
        let [x, y] =
            [ax + bx + cx, 3.0 - ay - by - cy].map(|sum| (sum / 3.0 * picture.width() as f32) as u32);
        *counts.entry(picture.get_pixel(x, y).0).or_default() += 1;
    }
    counts
}

#[test]
fn a_print_service_gets_several_colours_as_a_zip() {
    let served = serve(Lab::new());
    let lab = &served.lab;
    let id = named(lab);
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    let export = || lab.succeed("export", json!({"project": id, "open_in_slicer": true}));
    // In one colour, it is the same file as for everybody.
    let plain = export();
    assert!(plain.data["files"][0].as_str().unwrap().ends_with(".3mf"), "{}", plain.text);
    assert_eq!(served.ask(&format!("GET /api/projects/{id}/export/zip"), b"").status, 404);

    lab.succeed("set_colours", json!({"project": id, "name": "black"}));
    let answer = export();
    assert!(answer.data["files"][0].as_str().unwrap().ends_with("/Luna-2.zip"), "{}", answer.text);
    assert!(answer.text.contains("The STL file is open in TestSlicer."), "{}", answer.text);
    let [zip, stl, _] = exported(&answer);
    assert!(stl == exported(&plain)[1]);
    assert_eq!(served.ask(&format!("GET /api/projects/{id}/export/zip"), b"").body, zip);
    let names: Vec<_> = in_zip(&zip).into_iter().map(|file| file.0).collect();
    assert_eq!(names, ["Luna.obj", "Luna.mtl", "Luna.png"]);
    // Any colour is white there. Figure and base have twelve triangles each, as many as the name.
    let colours = colours_in(&zip);
    let [white, black] = [[255; 3], [0x26; 3]].map(|colour| colours[&colour]);
    assert!(white > 19 * black / 10 && white < 21 * black / 10, "{colours:?}");
}

pub(super) const RED: [u8; 3] = [200, 40, 30];
pub(super) const BLUE: [u8; 3] = [30, 60, 190];

/// A 3D model that is red on its left and blue on its right, in the shape of the workshop's figures.
pub(super) fn painted_block() -> Mesh {
    let corner = vec3(15.0, 8.0, 70.0) / 70.0;
    let mut mesh = cuboid(vec3(-corner.x, -corner.y, 0.0), corner);
    mesh.colors = mesh.positions.iter().map(|at| if at.x < 0.0 { RED } else { BLUE }).collect();
    mesh
}

/// A project with [`painted_block`] and a name on the base.
fn painted(lab: &Lab) -> String {
    let mesh = painted_block();
    let path = lab.folder.path().join("painted.ply");
    files::write_ply(&mesh, &mut File::create(&path).unwrap()).unwrap();
    let answer = lab.succeed("create_project", json!({"name": "Luna", "files": [path]}));
    let id = answer.data["project"].as_str().unwrap().to_owned();
    lab.succeed("set_base", json!({"project": id, "name": "Luna"}));
    id
}

pub(super) fn is_near(one: &[u8], other: [u8; 3]) -> bool {
    one.iter().zip(other).all(|(one, other)| one.abs_diff(other) < 40)
}

#[test]
fn a_print_service_prints_all_colours_of_the_3d_model() {
    let served = serve(Lab::new());
    let lab = &served.lab;
    let id = painted(lab);
    let project = || lab.succeed("get_project", json!({"project": id})).data;
    let grey = served.ask(&format!("GET /api/projects/{id}/picture"), b"").body;
    assert_eq!(project()["colours"]["all_from"], "model");

    let answer = lab.succeed("set_colours", json!({"project": id, "figure": "model"}));
    assert!(answer.text.starts_with("Done: gave the figure the colours of its 3D model."), "{}", answer.text);
    assert_eq!(answer.data["colours"]["full"], Value::Null);

    let answer = lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    let told = "Colours: all colours of the 3D model for the figure, light grey (#CDCBC5) for the base, black (#282828) \
                for the name.";
    assert!(answer.text.contains(told), "{}", answer.text);
    let colours = &answer.data["colours"];
    assert_eq!(
        colours["full"],
        json!({
            "base": {"colour": "#CDCBC5", "name": "light_grey", "number": 1},
            "name": {"colour": "#282828", "name": "black", "number": 1},
        })
    );
    assert_eq!(
        (&colours["filaments"], &colours["figure"], &colours["cost"]),
        (&json!([]), &json!([]), &Value::Null)
    );

    // The browser gets the shape once, and three bytes for each of its points.
    let made = lock(&lab.workshop.made).len();
    let answer = lab.succeed("set_colours", json!({"project": id, "base": "white"}));
    assert_eq!(lock(&lab.workshop.made).len(), made);
    let figure = format!("GET /api/projects/{id}/figures/{}", answer.data["figure"].as_str().unwrap());
    let fine = super::web::shape(&served.ask(&format!("{figure}/fine"), b""));
    let id_of = answer.data["colours"]["id"].as_str().unwrap();
    let bytes = served.ask(&format!("{figure}/colours/{id_of}"), b"").body;
    assert_eq!(bytes.len(), 3 * fine.positions.len());
    let near = |wanted: Vec3| {
        let points = fine.positions.iter().zip(bytes.chunks(3));
        points.min_by(|a, b| a.0.distance(wanted).total_cmp(&b.0.distance(wanted))).unwrap().1
    };
    assert!(is_near(near(vec3(-15.0, 0.0, 40.0)), RED), "{:?}", near(vec3(-15.0, 0.0, 40.0)));
    assert!(is_near(near(vec3(15.0, 0.0, 40.0)), BLUE), "{:?}", near(vec3(15.0, 0.0, 40.0)));
    assert_eq!(near(vec3(-20.0, 12.0, 0.0)), [0xF0, 0xEE, 0xE8]);
    assert!(served.ask(&format!("GET /api/projects/{id}/picture"), b"").body != grey);

    let answer = lab.succeed("export", json!({"project": id}));
    assert!(
        answer.text.contains("\nColours: all colours of the 3D model for the figure, white"),
        "{}",
        answer.text
    );
    let [zip, _, _] = exported(&answer);
    let counts = colours_in(&zip);
    assert!(counts.contains_key(&[0xF0, 0xEE, 0xE8]) && counts.contains_key(&[0x28; 3]));
    for wanted in [RED, BLUE] {
        let near: usize = counts.iter().filter(|(colour, _)| is_near(*colour, wanted)).map(|it| it.1).sum();
        // The two triangles of that side. Between the sides, one colour turns into the other.
        assert_eq!(near, 2, "{counts:?}");
    }
    let facts = project();
    let mut changes = facts["history"].as_array().unwrap().iter().map(|change| &change["changed"]["colours"]);
    assert_eq!(changes.find(|change| change.is_object()), Some(&json!({"figure": "model"})));
    assert_eq!(facts["changed_since_export"], false);

    // One filament means one colour.
    let one = json!({"project": id, "filaments": ["brown"]});
    assert!(lab.refuse("set_colours", one.clone()).contains("figure=\"one\" for a single one"));
    let mut both = one;
    both["figure"] = json!("one");
    let answer = lab.succeed("set_colours", both);
    assert!(answer.text.starts_with("Done: gave the figure one colour, chose brown for the figure."));
    assert_eq!(answer.data["colours"]["full"], Value::Null);
    lab.succeed("undo", json!({"project": id}));
    assert_eq!(project()["chosen_colours"]["figure"], "model");
}

#[test]
fn full_colour_and_the_way_back_are_one_change_each() {
    let lab = Lab::new();
    let id = painted(&lab);
    let set = |input: Value| {
        let mut input = input;
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    let now = || {
        let facts = lab.succeed("get_project", json!({"project": id})).data;
        let is_full = facts["colours"]["full"].is_object();
        (facts["chosen_colours"]["figure"].clone(), facts["recipe"]["method"].clone(), is_full)
    };
    let state = |figure: &str, method: &str| {
        (json!(figure), json!(method), method == "print-service" && figure != "one")
    };
    // What the history says of the latest change.
    let told_full = || {
        let mut facts = lab.succeed("get_project", json!({"project": id})).data;
        facts["history"].as_array_mut().unwrap().pop().unwrap()["changed"]["colours"]["full"].take()
    };
    let undo = || lab.succeed("undo", json!({"project": id}));
    lab.succeed("change_settings", json!({"project": id, "method": "filament-0.2"}));

    let refused = lab.refuse("set_colours", json!({"project": id, "full": true}));
    assert!(refused.starts_with("Full colour needs the colours of the photo or the 3D model."), "{refused}");
    let full = json!({"figure": "model", "full": true});
    let answer = set(full.clone());
    let told = "Done: gave the figure the colours of its 3D model, set the print method to powder print.";
    assert!(answer.text.starts_with(told), "{}", answer.text);
    assert_eq!((now(), told_full()), (state("model", "print-service"), json!(true)));
    undo();
    assert_eq!(now(), state("one", "filament-0.2"));

    // Back to a few filaments, or to a single one, for the printer that it was meant for before.
    set(full.clone());
    let answer = set(json!({"full": false}));
    assert!(
        answer.text.starts_with("Done: set the print method to filament, 0.2 mm nozzle."),
        "{}",
        answer.text
    );
    assert_eq!((now(), told_full()), (state("model", "filament-0.2"), json!(false)));
    undo();
    let one = json!({"figure": "one", "filaments": [], "full": false});
    set(one.clone());
    assert_eq!(now(), state("one", "filament-0.2"));
    undo();
    assert_eq!(now(), state("model", "print-service"));

    // Colours that only full colour has room for don't bar the way back.
    set(json!({"full": false, "filaments": ["red", "blue", "white", "black"]}));
    set(json!({"full": true, "base": "green", "name": "pink"}));
    assert!(set(json!({"full": false})).data["colours"]["filaments"].as_array().unwrap().len() <= 4);

    // Whoever has chosen a print service for one colour gets it back.
    set(one.clone());
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    set(full);
    set(one);
    assert_eq!(now(), state("one", "print-service"));
    set(json!({"figure": "model", "full": false}));
    assert_eq!(now(), state("model", "filament-0.2"));
}

/// The name of each filament that a print needs.
fn names(answer: &Answer) -> Vec<String> {
    let filaments = answer.data["colours"]["filaments"].as_array().unwrap();
    filaments.iter().map(|it| it["colour"]["name"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn filament_prints_the_colours_of_the_3d_model_with_a_few_of_them() {
    let served = serve(Lab::new());
    let lab = &served.lab;
    let id = painted(lab);
    let set = |input: Value| {
        let mut input = input;
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    let plain = exported(&lab.succeed("export", json!({"project": id})));
    let made = lock(&lab.workshop.made).len();
    let answer = set(json!({"figure": "model"}));
    assert_eq!(lock(&lab.workshop.made).len(), made, "the shape stays");
    let colours = &answer.data["colours"];
    let suggested = names(&answer);
    assert!(suggested.contains(&"red".into()) && (2..4).contains(&suggested.len()), "{suggested:?}");
    assert_eq!((&colours["is_suggestion"], &colours["is_fine"]), (&json!(true), &json!(true)));
    assert_eq!(colours["figure"], json!((1..=suggested.len()).collect::<Vec<_>>()));
    assert!(answer.text.contains("set_colours(full=true) prints all"), "{}", answer.text);
    assert_eq!(answer.pictures.len(), 1);
    // It is known without any work, too.
    let project = lab.succeed("get_project", json!({"project": id}));
    assert_eq!(&project.data["colours"], colours);

    // The filaments that the person has count from the next time on when the app chooses.
    tell(&served, json!(["#C0392B", "#262626"]));
    assert_eq!(lab.succeed("get_project", json!({"project": id})).data["colours"], *colours);
    let answer = set(json!({"filaments": []}));
    assert!(answer.text.starts_with("Done: left the filaments of the figure to the app."), "{}", answer.text);
    let own = names(&answer);
    assert!(own.iter().all(|name| ["red", "black"].contains(&&**name)), "{own:?}");

    let answer = set(json!({"filaments": ["blue", "red", "blue"]}));
    assert!(answer.text.starts_with("Done: chose blue, red for the figure."), "{}", answer.text);
    let colours = &answer.data["colours"];
    assert_eq!((names(&answer), &colours["figure"]), (vec!["blue".into(), "red".into()], &json!([1, 2])));
    // Red is the lighter one.
    assert_eq!([&colours["base"], &colours["name"]], [2, 1]);
    assert!(answer.text.contains("the base is in 2 and the name is in 1"), "{}", answer.text);
    let figure = format!("GET /api/projects/{id}/figures/{}", answer.data["figure"].as_str().unwrap());
    let fine = super::web::shape(&served.ask(&format!("{figure}/fine"), b""));
    let bytes = served.ask(&format!("{figure}/colours/{}", colours["id"].as_str().unwrap()), b"").body;
    assert_eq!(bytes.len(), fine.positions.len());
    for (x, filament) in [(-15.0, 1), (15.0, 0)] {
        let far = |at: &Vec3| at.distance(vec3(x, 0.0, 40.0));
        let points = fine.positions.iter().zip(&bytes);
        let nearest = points.min_by(|a, b| far(a.0).total_cmp(&far(b.0))).unwrap();
        assert_eq!(*nearest.1, filament, "{x}");
    }

    // The 3MF has more triangles than the shape alone, which stays the same.
    let [three_mf, stl, _] = exported(&lab.succeed("export", json!({"project": id})));
    assert!(stl == plain[1]);
    let count = |file: &[u8]| model_in(file).matches("<triangle ").count();
    assert!(count(&three_mf) > count(&plain[0]));
    let read = |file: &[u8]| files::read(file, files::Format::ThreeMf).unwrap();
    let volume = |mesh: &Mesh| mesh.volume();
    let [cut, whole] = [read(&three_mf), read(&plain[0])];
    assert!((volume(&cut) - volume(&whole)).abs() < 0.001 * volume(&whole));

    // However many colours somebody tries, there is one picture of them.
    let pictures = fs::read_dir(answer.pictures[0].file.parent().unwrap()).unwrap();
    let pictures =
        pictures.filter(|it| it.as_ref().unwrap().file_name().to_string_lossy().starts_with("coloured"));
    assert_eq!(pictures.count(), 1);

    let changes = || {
        let project = lab.succeed("get_project", json!({"project": id})).data;
        let history = project["history"].as_array().unwrap().clone();
        history.into_iter().map(|change| change["changed"]["colours"].clone()).collect::<Vec<_>>()
    };
    let last = changes();
    assert_eq!(last[last.len() - 3], json!({"figure": "model"}));
    assert_eq!(last[last.len() - 2], json!({"filaments_by_app": true}));
    assert_eq!(last[last.len() - 1]["filaments"][1]["name"], "red");
}

#[test]
fn a_filament_that_nothing_is_like_is_not_used() {
    let lab = Lab::new();
    let id = painted(&lab);
    let choose = |filaments: Value| {
        lab.succeed("set_colours", json!({"project": id, "figure": "model", "filaments": filaments}))
    };
    let answer = choose(json!(["yellow", "red", "blue"]));
    assert_eq!(names(&answer), ["red", "blue"]);
    let colours = &answer.data["colours"];
    let yellow = json!([{"colour": "#F1C232", "name": "yellow", "number": 1}]);
    assert_eq!((&colours["unused"], &colours["figure"]), (&yellow, &json!([1, 2])));
    let told = "Chosen, but no area gets it: yellow.";
    assert!(answer.text.contains(told), "{}", answer.text);
    // Everybody hears the same, also without any work, and nobody loads a filament that isn't needed.
    let project = lab.succeed("get_project", json!({"project": id}));
    assert!(project.data["colours"] == *colours && project.text.contains(told), "{}", project.text);
    let answer = lab.succeed("export", json!({"project": id}));
    assert!(answer.text.contains("\nColours: 1 red, 2 blue\n"), "{}", answer.text);
    assert!(!model_in(&exported(&answer)[0]).contains("#F1C232"));

    // It is still chosen, and used as soon as something needs it.
    let answer = lab.succeed("set_colours", json!({"project": id, "base": "yellow"}));
    assert_eq!(
        (names(&answer), &answer.data["colours"]["base"]),
        (vec!["yellow".into(), "red".into(), "blue".into()], &json!(1))
    );
    assert_eq!(answer.data["colours"]["filaments"][0]["share"], 0.0);
    assert!(answer.text.contains("Colours: 1 yellow, 2 red "), "{}", answer.text);
}

#[test]
fn says_where_another_colour_has_to_do() {
    let lab = Lab::new();
    let id = painted(&lab);
    let set = |mut input: Value| {
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    // A print service has room for more colours than a printer.
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    set(json!({"figure": "model", "base": "white", "name": "yellow"}));
    for (colour, z) in [("green", 30.0), ("black", 40.0), ("pink", 50.0)] {
        set(json!({"at": [-15, 0, z], "size_mm": 6, "colour": colour}));
    }
    let answer = lab.succeed("change_settings", json!({"project": id, "method": "filament-0.4"}));
    let (all, colours) = (names(&answer), &answer.data["colours"]);
    assert_eq!(all.len(), 4);
    let number = |of: &Value| all[of.as_u64().unwrap() as usize - 1].clone();
    let places = colours["places"].as_array().unwrap();
    let asked = places.iter().map(|place| (number(&place["filament"]), place["colour"]["name"].clone()));
    let parts = [("base", "white"), ("name", "yellow")].map(|it| (number(&colours[it.0]), json!(it.1)));
    let others: Vec<_> = asked.chain(parts).filter(|(filament, wanted)| wanted != filament).collect();
    assert!(!others.is_empty(), "{colours}");
    for (filament, wanted) in others {
        let wanted = wanted.as_str().unwrap();
        assert!(answer.text.contains(&format!("(instead of {wanted})")), "{filament}: {}", answer.text);
    }
    assert!(answer.text.contains("One print has at most 4 colours"), "{}", answer.text);
}

#[test]
fn a_look_at_one_colour_loses_nothing() {
    let served = serve(Lab::new());
    let lab = &served.lab;
    let id = painted(lab);
    let set = |mut input: Value| {
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    set(json!({"figure": "model", "filaments": ["red", "blue"]}));
    let before = set(json!({"at": [-15, 0, 60], "size_mm": 3, "colour": "black"}));
    let one = set(json!({"figure": "one", "filaments": []}));
    assert_eq!(one.data["colours"]["places"], json!([]));
    set(json!({"base": "white"}));
    let back = set(json!({"figure": "model"}));
    assert!(back.text.contains("brought back what was chosen for them before"), "{}", back.text);
    assert_eq!(names(&back), ["red", "blue", "black", "white"]);
    assert_eq!(back.data["colours"]["places"], before.data["colours"]["places"]);
    let project = lab.succeed("get_project", json!({"project": id})).data;
    let changed = &project["history"].as_array().unwrap().last().unwrap()["changed"]["colours"];
    assert_eq!((&changed["figure"], &changed["place"]), (&json!("model"), &Value::Null));
    assert_eq!(changed["filaments"].as_array().unwrap().len(), 2);

    // Together with the name, it would be too much for one print. So the app chooses anew.
    set(json!({"figure": "one"}));
    set(json!({"name": "green"}));
    let back = set(json!({"figure": "model"}));
    assert!(!back.text.contains("brought back"), "{}", back.text);
    assert_eq!(
        (&back.data["colours"]["is_suggestion"], &back.data["colours"]["places"]),
        (&json!(true), &json!([]))
    );
}

#[test]
fn a_named_filament_is_for_the_whole_figure() {
    let lab = Lab::new();
    let id = painted(&lab);
    let set = |mut input: Value| {
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    set(json!({"figure": "model", "filaments": ["red"]}));
    let dotted = set(json!({"at": [-15, 0, 60], "size_mm": 3, "colour": "blue"}));
    assert_eq!(
        (names(&dotted), &dotted.data["colours"]["figure"]),
        (vec!["red".into(), "blue".into()], &json!([1]))
    );
    // Only a dot has had the blue so far. Whoever names it for the figure gets it there.
    let answer = set(json!({"filaments": ["red", "blue"]}));
    assert!(answer.text.starts_with("Done: chose red, blue for the figure."), "{}", answer.text);
    assert_eq!(answer.data["colours"]["figure"], json!([1, 2]));
    assert!(answer.data["colours"]["filaments"][1]["share"].as_f64().unwrap() > 0.3);
    // A dot in a colour that the figure itself doesn't have stays whatever filaments that gets.
    set(json!({"filaments": ["red"]}));
    set(json!({"at": [-15, 0, 60], "size_mm": 3, "colour": "blue"}));
    let answer = set(json!({"filaments": ["red", "white"]}));
    assert_eq!(answer.data["colours"]["places"].as_array().unwrap().len(), 1, "{}", answer.text);
}

#[test]
fn a_print_has_four_colours_at_most() {
    let lab = Lab::new();
    let id = painted(&lab);
    let with = |input: Value| {
        let mut input = input;
        input["project"] = json!(id);
        input
    };
    let limit = "At most 4 colours on one figure, base and name included. Take one out first.";
    let three = json!({"figure": "model", "filaments": ["red", "blue", "white"], "base": "black"});
    lab.succeed("set_colours", with(three));
    assert_eq!(lab.refuse("set_colours", with(json!({"name": "pink"}))), limit);
    let five = json!({"filaments": ["red", "blue", "white", "black", "green"]});
    assert_eq!(lab.refuse("set_colours", with(five)), limit);
    // What the app chooses leaves room for the others.
    let answer = lab.succeed("set_colours", with(json!({"filaments": [], "name": "pink"})));
    let names = names(&answer);
    assert!(names.len() <= 4 && names.contains(&"black".into()) && names.contains(&"pink".into()));

    // Without a base it could be more. When that comes back, the choice stays as it is, and one can be taken out.
    lab.succeed("set_base", json!({"project": id, "shape": "none"}));
    lab.succeed("set_colours", with(json!({"filaments": ["red", "blue", "white", "green"]})));
    let answer = lab.succeed("set_base", json!({"project": id, "shape": "oval"}));
    assert_eq!(
        lab.succeed("get_project", json!({"project": id})).data["chosen_colours"]["filaments"],
        json!(["#C0392B", "#2F5FAE", WHITE, "#3F8A4A"])
    );
    assert!(super::colours::names(&answer).len() <= 4);
    lab.succeed("set_colours", with(json!({"filaments": ["red", "blue", "white"]})));
    let answer = lab.succeed("set_colours", with(json!({"filaments": ["red", "blue"]})));
    assert_eq!(super::colours::names(&answer), ["red", "blue", "black", "pink"]);
}

/// The filament that a finished figure has at a place, counted from 0.
fn filament_at(served: &Served, id: &str, place: Vec3) -> u8 {
    let facts = served.lab.succeed("get_project", json!({"project": id})).data;
    let figure = format!("GET /api/projects/{id}/figures/{}", facts["figure"].as_str().unwrap());
    let fine = super::web::shape(&served.ask(&format!("{figure}/fine"), b""));
    let colours = facts["colours"]["id"].as_str().unwrap();
    let bytes = served.ask(&format!("{figure}/colours/{colours}"), b"").body;
    let points = fine.positions.iter().zip(bytes);
    points.min_by(|a, b| a.0.distance(place).total_cmp(&b.0.distance(place))).unwrap().1
}

#[test]
fn a_corrected_place_stays_through_other_changes() {
    let served = serve(Lab::new());
    let lab = &served.lab;
    let id = painted(lab);
    let set = |input: Value| {
        let mut input = input;
        input["project"] = json!(id);
        lab.succeed("set_colours", input)
    };
    set(json!({"figure": "model", "filaments": ["red", "blue"]}));
    // Red on the left and blue on the right. The feet of this figure are below 4 mm.
    let [left, right] = [-15.0, 15.0].map(|x| vec3(x, 0.0, 40.0));
    assert_eq!([left, right].map(|at| filament_at(&served, &id, at)), [0, 1]);

    let answer = set(json!({"at": [-14.0, 0.0, 40.0], "colour": "white"}));
    assert!(answer.text.starts_with("Done: coloured the area at [-15, 0, 40] in white."), "{}", answer.text);
    assert!(answer.text.contains("Coloured by hand: the area at [-15, 0, 40] in white."), "{}", answer.text);
    assert_eq!(names(&answer), ["red", "blue", "white"]);
    let white = json!({"colour": WHITE, "name": "white", "number": 1});
    let place = json!({"at": [-15.0, 0.0, 40.0], "size_mm": null, "colour": white, "filament": 3});
    assert_eq!(answer.data["colours"]["places"], json!([place]));
    assert_eq!([left, right].map(|at| filament_at(&served, &id, at)), [2, 1]);

    // On the base there is one colour, and in the air none.
    let refuse = |at: Value| lab.refuse("set_colours", json!({"project": id, "at": at, "colour": "white"}));
    assert_eq!(
        refuse(json!([18, 10, 4])),
        "[18, 10, 4] is on the base, which has one colour. Choose it with base."
    );
    assert!(refuse(json!([-19.5, 0, 40])).starts_with("[-19.5, 0, 40] isn't on the surface."));

    // A dot of the size of an eye, on top.
    let eye = json!({"at": [-15.0, 0.0, 60.0], "size_mm": 1.5, "colour": "black"});
    let answer = set(eye.clone());
    assert!(answer.text.contains("a dot of 1.5 mm at [-15, 0, 60] in black"), "{}", answer.text);
    let is_there = |height: f32| {
        let at = |z: f32| vec3(-15.0, 0.0, 4.0 + (z - 4.0) * height / 70.0) * vec3(height / 70.0, 1.0, 1.0);
        [40.0, 60.0, 62.0].map(|z| filament_at(&served, &id, at(z)))
    };
    assert_eq!(is_there(70.0), [2, 3, 2]);
    // The same place in another size and colour is still one place, and so is the same area.
    let count = |answer: &Answer| answer.data["colours"]["places"].as_array().unwrap().len();
    let mut smaller = eye.clone();
    smaller["size_mm"] = json!(1.0);
    assert_eq!(count(&set(smaller)), 2);
    assert_eq!(count(&set(json!({"at": [-15.0, 3.0, 30.0], "colour": "white"}))), 2);
    set(eye);

    for (operation, input) in [
        ("set_base", json!({"name": "Rex", "shape": "round"})),
        ("change_settings", json!({"height_mm": 80.0})),
        ("repair", json!({"action": "thicken", "at": [15.0, 0.0, 50.0], "radius_mm": 8.0, "amount_mm": 0.5})),
        ("set_colours", json!({"filaments": ["red", "blue", "white", "black"], "base": "white"})),
    ] {
        let mut input = input;
        input["project"] = json!(id);
        let answer = lab.succeed(operation, input);
        assert_eq!(names(&answer), ["red", "blue", "white", "black"], "{operation}");
        let height = if operation == "set_base" { 70.0 } else { 80.0 };
        assert_eq!(is_there(height), [2, 3, 2], "{operation}");
    }

    // Whoever takes a colour out means the places, too.
    let answer = set(json!({"filaments": ["red", "blue", "white"]}));
    assert!(
        answer.text.contains("took back what was coloured by hand in one that is out"),
        "{}",
        answer.text
    );
    assert_eq!((count(&answer), names(&answer).len()), (1, 3));
    lab.succeed("undo", json!({"project": id}));
    assert_eq!(is_there(80.0), [2, 3, 2]);

    // A print service has no areas of one colour, but dots.
    let answer = lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    assert_eq!(count(&answer), 1);
    assert!(answer.text.contains("Coloured by hand: a dot of 1.7 mm"), "{}", answer.text);
    let area = json!({"project": id, "at": [-17.0, 0.0, 40.0], "colour": "white"});
    assert!(lab.refuse("set_colours", area).contains("size_mm"));
    let figure = format!("GET /api/projects/{id}/figures/{}", answer.data["figure"].as_str().unwrap());
    let fine = super::web::shape(&served.ask(&format!("{figure}/fine"), b""));
    let colours = answer.data["colours"]["id"].as_str().unwrap();
    let bytes = served.ask(&format!("{figure}/colours/{colours}"), b"").body;
    let black = bytes.as_chunks::<3>().0.iter().zip(&fine.positions);
    let black: Vec<_> = black.filter(|(colour, at)| **colour == [0x26; 3] && at.z > 30.0).collect();
    assert!(black.len() > 3 && black.iter().all(|(_, at)| at.z > 60.0 && at.z < 75.0), "{black:?}");

    // Another 3D model is another animal.
    lab.succeed("add_files", json!({"project": id, "files": [lab.model()]}));
    let project = lab.succeed("get_project", json!({"project": id})).data;
    assert_eq!(project["chosen_colours"]["places"], Value::Null);
}

#[test]
fn the_history_and_the_browser_know_the_places() {
    let served = serve(Lab::new());
    let lab = &served.lab;
    let id = painted(lab);
    lab.succeed("set_colours", json!({"project": id, "figure": "model", "filaments": ["red", "blue"]}));
    let answer = lab.succeed("set_colours", json!({"project": id, "at": [-15, 0, 40], "colour": "blue"}));
    let project = lab.succeed("get_project", json!({"project": id})).data;
    let last = project["history"].as_array().unwrap().last().unwrap()["changed"]["colours"].clone();
    assert_eq!((&last["place"]["colour"]["name"], &last["place"]["at"][2]), (&json!("blue"), &json!(40.0)));

    let figure = answer.data["figure"].as_str().unwrap();
    let ask = |of: &str| served.ask(&format!("GET /api/projects/{id}/figures/{figure}/{of}"), b"");
    let bytes = ask("markings/model").body;
    let fine = super::web::shape(&ask("fine"));
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    let (shares, numbers) = bytes[4..].split_at(4 * count);
    let share: f32 = shares.as_chunks().0.iter().map(|share| f32::from_le_bytes(*share)).sum();
    assert!((share - 1.0).abs() < 0.001 && numbers.len() == 2 * fine.positions.len());
    let on_base = numbers.as_chunks().0.iter().filter(|number| u16::from_le_bytes(**number) == u16::MAX);
    let bottom = fine.positions.iter().filter(|at| at.z == 0.0).count();
    assert!(bottom > 0 && on_base.count() >= bottom);
    assert_eq!(ask("markings/photo-0").status, 404);
}

#[test]
fn colours_belong_to_their_3d_model() {
    let lab = Lab::new();
    let id = painted(&lab);
    let chosen =
        || lab.succeed("get_project", json!({"project": id})).data["chosen_colours"]["figure"].clone();
    lab.succeed("set_colours", json!({"project": id, "figure": "model", "base": "white"}));
    lab.succeed("add_files", json!({"project": id, "files": [lab.model()]}));
    assert_eq!(chosen(), "one");
    lab.succeed("undo", json!({"project": id}));
    assert_eq!(chosen(), "model");
}

#[test]
fn nobody_exports_colours_that_they_have_not_seen() {
    let lab = Lab::new();
    lab.engine.address.set("http://127.0.0.1:4747".into()).unwrap();
    let id = named(&lab);
    let seen = lab.succeed("get_project", json!({"project": id})).data;
    let meant = json!({"project": id, "figure": seen["figure"], "colours": seen["colours"]["id"]});
    lab.succeed("export", meant.clone());
    let is_old = || lab.succeed("get_project", json!({"project": id})).data["changed_since_export"].clone();
    assert_eq!(is_old(), false);

    let codex = Caller::agent("Codex");
    lab.run_for(&codex, "look", json!({"project": id}), PATIENCE);
    // The question of an agent is void as soon as the colours are others.
    let work = lab.run_for(&codex, "export", json!({"project": id}), PATIENCE).work.unwrap();
    lab.succeed("set_colours", json!({"project": id, "name": "black"}));
    let answer = lab.run_for(&codex, "wait", json!({"work": work}), PATIENCE);
    assert!(answer.failed && answer.text.contains("The project has changed since then"), "{answer:?}");
    assert_eq!(is_old(), true);
    let answer = lab.run("export", meant);
    assert_eq!((answer.failed, &answer.data["refusal"]), (true, &json!("changed")));

    // And the agent learns of it with its next answer.
    let answer = lab.run_for(&codex, "look", json!({"project": id}), PATIENCE);
    assert!(answer.text.contains("Meanwhile, a person has changed this project."), "{}", answer.text);
}

#[test]
fn a_person_sees_the_colours_that_an_agent_has_chosen() {
    let lab = Lab::new();
    lab.engine.address.set("http://127.0.0.1:4747".into()).unwrap();
    let id = named(&lab);
    let codex = Caller::agent("Codex");
    lab.run_for(&codex, "set_colours", json!({"project": id, "base": "white"}), PATIENCE);
    let work = lab.run_for(&codex, "export", json!({"project": id}), PATIENCE).work.unwrap();
    let asks = json!(lab.engine.works.now())[0]["asks"].clone();
    let colours = &asks["changes"][0]["changed"]["colours"];
    assert_eq!(colours["base"]["name"], "white");
    assert_eq!(asks["before"], Value::Null, "the shape is the same, so there is nothing to compare");
    lab.succeed("cancel", json!({"work": work}));
}

#[test]
fn refuses_what_does_not_work_and_names_the_way_out() {
    let lab = Lab::new();
    let id = lab.project();
    for (mut input, way_out) in [
        (json!({}), "figure, full, filaments, base, name or brightness"),
        (json!({"at": [0, 0, 40], "colour": "black"}), "The figure has one colour"),
        (json!({"at": [0, 0, 40]}), "which colour it gets"),
        (json!({"size_mm": 2.0, "colour": "black"}), "say where with at"),
        (json!({"at": [0, 0, 40], "colour": "black", "base": "white"}), "in a call of its own"),
        (json!({"figure": "model"}), "The 3D model has no colours. Name one filament"),
        (json!({"name": "black"}), "Write one with set_base first"),
        (json!({"base": "mauve"}), "Take one of white, ivory"),
        (json!({"filaments": ["brown", "black"]}), "Name one filament"),
        (json!({"filaments": ["brown", "mauve"]}), "Take one of white, ivory"),
    ] {
        input["project"] = json!(id);
        let answer = lab.refuse("set_colours", input);
        assert!(answer.contains(way_out), "{answer}");
    }
    lab.succeed("set_base", json!({"project": id, "shape": "none"}));
    let answer = lab.refuse("set_colours", json!({"project": id, "base": "black"}));
    assert!(answer.contains("Add one with set_base first"), "{answer}");
}

#[test]
fn older_projects_have_one_colour() {
    let lab = Lab::new();
    let id = named(&lab);
    let file = lab.file(&id, "project.json");
    let mut project: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert!(!project.to_string().contains("colours"), "nothing is written as long as nobody has chosen one");
    for format in 1..=4 {
        project["format"] = format.into();
        fs::write(&file, project.to_string()).unwrap();
        let project = Project::load(&lab.engine.folder(&id)).unwrap();
        assert!(project.state().filaments(&[]).is_open());
    }
}

/// Which filaments the person has.
fn tell(served: &Served, filaments: Value) {
    let reply = served.ask("POST /api/filaments", json!({"filaments": filaments}).to_string().as_bytes());
    assert_eq!(reply.status, 200, "{}", reply.text());
}

#[test]
fn the_filaments_of_a_person_count_for_all_projects() {
    let served = serve(Lab::new());
    let id = named(&served.lab);
    let own = |served: &Served| {
        served.lab.succeed("get_project", json!({"project": id})).data["own_filaments"].clone()
    };
    assert_eq!(own(&served), Value::Null);
    served.lab.engine.set_full_control(true).unwrap();
    tell(&served, json!([BLACK, "#855630", BLACK]));
    let expected = json!([
        {"colour": BLACK, "name": "black", "number": 1},
        {"colour": "#855630", "name": "brown", "number": 1},
    ]);
    assert_eq!(own(&served), expected);
    assert!(served.lab.engine.full_control(), "the other settings stay");
    let answer = served.lab.succeed("get_project", json!({"project": id}));
    let told = "Filaments that the person has: black, brown (#855630).";
    assert!(answer.text.contains(told), "{}", answer.text);

    let served = serve(stop(served));
    served.lab.engine.set_full_control(false).unwrap();
    assert_eq!(own(&served), expected);
    tell(&served, json!([]));
    assert_eq!(own(&served), Value::Null);
    assert_eq!(served.ask("POST /api/filaments", br#"{"filaments": ["mauve"]}"#).status, 422);
}

#[test]
fn the_browser_gets_one_byte_for_each_point() {
    let served = serve(Lab::new());
    let id = named(&served.lab);
    let get = |path: &str| served.ask(&format!("GET /api/projects/{id}/{path}"), b"");
    let grey = get("picture").body;
    let answer = served.lab.succeed("set_colours", json!({"project": id, "base": "white", "name": "black"}));
    let (figure, colours) = (answer.data["figure"].as_str().unwrap(), &answer.data["colours"]["id"]);
    let path = format!("figures/{figure}/colours/{}", colours.as_str().unwrap());
    let bytes = get(&path).body;
    // Three blocks with eight points each.
    assert_eq!(bytes, [[0; 8], [1; 8], [2; 8]].concat());
    assert!(get("picture").body != grey, "the list of projects shows the colours too");
    served.lab.succeed("undo", json!({"project": id}));
    assert_eq!(get("picture").body, grey);
    assert_eq!(get(&path).status, 404);
}
