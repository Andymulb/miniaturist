//! The whole way with the real parts, from raw models to the files for printing.

use std::f32::consts::PI;

use miniaturist_geometry::{
    files::Format,
    picture::{PictureSize, outline},
    solid::union,
};

use super::*;
use crate::workshop::RealWorkshop;

/// An engine that makes and compares real figures.
fn lab() -> Lab {
    let mut lab = Lab::new();
    let home = lab.folder.path().join("real");
    fs::create_dir(&home).unwrap();
    let screen =
        Screen { show_page: |_| {}, open_in_slicer: |_| None, first_slicer: || None, reveal: |_| true };
    let workshop = Box::new(RealWorkshop::default());
    lab.engine = Engine::open_with(
        home,
        workshop,
        drafts::quick_ai(lab.folder.path()),
        screen,
        Times::default(),
        Ipv4Addr::LOCALHOST,
    )
    .unwrap();
    lab
}

fn save(model: &Mesh, lab: &Lab) -> PathBuf {
    let file = lab.folder.path().join("animal.stl");
    files::write_stl(model, File::create(&file).unwrap()).unwrap();
    file
}

/// An animal without a head, 40 mm high, with legs of this thickness in mm.
fn animal(leg: f32) -> Mesh {
    let body = cuboid(vec3(-25.0, -10.0, 20.0), vec3(25.0, 10.0, 40.0));
    let half = vec3(leg / 2.0, leg / 2.0, 0.0);
    let [a, b, c, d] = [(-20.0, -6.0), (20.0, -6.0), (-20.0, 6.0), (20.0, 6.0)]
        .map(|(x, y)| cuboid(vec3(x, y, 0.0) - half, vec3(x, y, 21.0) + half));
    union(&[&body, &a, &b, &c, &d]).unwrap()
}

#[test]
fn raw_models_become_files_for_printing() {
    let lab = lab();
    let found = |name, input, part: &str| {
        let answer = lab.succeed(name, input);
        assert!(answer.text.contains(part), "{part}: {}", answer.text);
        answer
    };
    // Each project has a model of its own, and each print method its own limits.
    for (name, leg, part) in [("Luna", 8.0, "): passed. "), ("Rex", 3.3, "legs are thinner than 2.5 mm")] {
        let file = save(&animal(leg), &lab);
        found("create_project", json!({"name": name, "files": [file], "height_mm": 25}), part);
    }
    let service = json!({"project": "rex", "method": "print-service"});
    found("change_settings", service, "legs are thinner than 3 mm");
    found("repair", json!({"project": "rex", "action": "fix"}), "): passed. ");
    let answer = found("set_base", json!({"project": "rex", "name": "Rex"}), "): passed. ");
    let size = answer.data["print_check"]["size_with_base_mm"].clone();

    found("export", json!({"project": "rex"}), "Rex.3mf");
    for name in ["Rex.3mf", "Rex.stl"] {
        let bytes = fs::read(lab.file("rex", "export").join(name)).unwrap();
        let mut printed = files::read(&bytes, Format::detect(name, &bytes).unwrap()).unwrap();
        printed.weld();
        assert!(printed.surface().is_closed() && printed.body_labels().1 == 1, "{name}");
        let measured = printed.bounds().unwrap().size().to_array().map(f64::from);
        for (measured, told) in measured.iter().zip(size.as_array().unwrap()) {
            assert!((measured - told.as_f64().unwrap()).abs() < 0.01, "{measured}, not {told}");
        }
    }
}

#[test]
fn a_photo_tells_how_to_turn_a_model_that_stands_on_its_head() {
    let lab = lab();
    let mut model = union(&[&animal(8.0), &cuboid(vec3(20.0, -5.0, 30.0), vec3(38.0, 5.0, 52.0))]).unwrap();
    // Taken from behind its left side and a little above.
    let size = PictureSize { width: 600, height: 600 };
    let camera = Camera::around(model.bounds().unwrap(), 200.0, 15.0, size);
    let shape = outline(&model, &camera, size);
    let photo = lab.picture(600, "photo.png", |x, y| shape.get_pixel(x, y).0[0]);
    model.transform(Affine3A::from_rotation_x(PI));

    lab.succeed("create_project", json!({"name": "Luna", "files": [save(&model, &lab), photo]}));
    let compare = || lab.succeed("compare_with_photos", json!({"project": "luna"})).text;
    let answer = compare();
    let next = "Next: turn the figure with change_settings(up=\"-z\"), because that side is up in the photo.";
    assert!(answer.contains("the outline matches to within") && answer.ends_with(next), "{answer}");

    lab.succeed("change_settings", json!({"project": "luna", "up": "-z"}));
    let answer = compare();
    let (_, turn) = answer.split_once("change_settings(turn=").unwrap_or_else(|| panic!("{answer}"));
    let turn: f32 = turn.split_once(')').unwrap().0.parse().unwrap();
    lab.succeed("change_settings", json!({"project": "luna", "turn": turn}));
    let answer = compare();
    assert!(answer.contains("the outline matches to within"), "{answer}");
    assert!(!answer.contains("turn"), "{answer}");
}
