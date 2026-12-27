//! What the operations say and show.

use image::{ImageEncoder, Luma, Rgb, RgbImage, codecs::jpeg::JpegEncoder};

use super::*;

/// Every picture has to exist and fit into what AI services look at.
fn check_pictures(answer: &Answer, count: usize) {
    assert_eq!(answer.pictures.len(), count, "{answer:?}");
    for picture in &answer.pictures {
        let (width, height) = image::open(&picture.file).unwrap().to_rgb8().dimensions();
        assert!(width.max(height) <= 1568 && width.min(height) > 200, "{width} x {height}: {picture:?}");
    }
}

#[test]
fn lists_problems_with_place_and_repair() {
    let lab = Lab::new();
    let id = lab.project();
    let answer = lab.succeed("check_print", json!({"project": id}));
    check_pictures(&answer, 1);
    let problem = &answer.data["print_check"]["problems"][0];
    let name = problem["id"].as_str().unwrap();
    assert!(name.starts_with("thin-leg-1-"), "{name}");
    assert_eq!(problem["at"], json!([10.0, 5.0, 11.0]));
    assert_eq!(
        problem["repair"],
        json!({"action": "thicken", "at": [10.0, 5.0, 11.0], "radius_mm": 7.0, "amount_mm": 0.4})
    );
    let expected = format!(
        "- {name}: a leg is 1.9 mm thick at 7 mm above the base and should have 2.5 mm, at [10, 5, 11]. The repair \
         \"fix\" would make it 0.4 mm thicker than the raw model on each side around [10, 5, 11] with a reach of 7 mm."
    );
    assert!(answer.text.contains(&expected), "{}", answer.text);
    assert!(answer.text.contains("Next: repair(action=\"fix\") carries out"), "{}", answer.text);
    // The figure alone is 70 mm high.
    let measured = "NOT passed, 1 problem. 1 cm³ in a box of 40 x 24 x 74 mm with its base.\n";
    assert!(answer.text.contains(measured), "{}", answer.text);
    assert_eq!(answer.data["print_check"]["size_with_base_mm"], json!([40.0, 24.0, 74.0]));

    // Only this operation names every warning in its sentences.
    let answer = lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    let short = "passed, 3 warnings. 1 cm³ in a box of 40 x 24 x 74 mm with its base.\n\
                 - a leg is 1.9 mm thick at 7 mm above the base and should have 2.5 mm\n\
                 - 2 parts are thinner than 2 mm\n\
                 All feet stand on the base. Base: 40 x 24 mm, 4 mm high.\n\
                 Photo match:";
    assert!(answer.text.contains(short), "{}", answer.text);
    let check = &answer.data["print_check"];
    assert_eq!((check["problems"].as_array().unwrap().len(), &check["warnings"]), (3, &json!(3)));
    let check = lab.succeed("check_print", json!({"project": id}));
    assert!(check.text.contains("\n- thin-part-2-"), "{}", check.text);
    // A thin part gets nothing where it is thick enough. A leg needs its material all around.
    let repairs = [0, 1].map(|i| &answer.data["print_check"]["problems"][i]["repair"]);
    assert_eq!((repairs[0].get("below_mm"), &repairs[1]["below_mm"]), (None, &json!(2.0)));
    assert_eq!(check.data, answer.data);
}

#[test]
fn one_repair_does_everything_that_the_check_suggests() {
    let lab = Lab::new();
    let id = lab.project();
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    lab.succeed("set_base", json!({"project": id, "name": "hidden"}));
    let answer = lab.succeed("check_print", json!({"project": id}));
    assert_eq!(answer.data["print_check"]["warnings"], json!(1));
    let answer = lab.succeed("repair", json!({"project": id, "action": "fix"}));
    let done = "Done: carried out 3 repairs: the 1 suggested and 2 that showed up afterwards.";
    assert!(answer.text.starts_with(done), "{}", answer.text);
    let passed = "Print check (powder print, measured to ±0.2 mm): passed. 1 cm³ in a box of 40 x 24 x 74 mm with its \
                  base. The thinnest leg is 2.7 mm thick, at [10, 5, 11].\n";
    assert!(answer.text.contains(passed), "{}", answer.text);
    check_pictures(&answer, 1);
    let answer = lab.succeed("compare_with_photos", json!({"project": id}));
    for told in [
        "What was thickened on purpose isn't counted.",
        "Changed on purpose: 3 x thickened by up to 0.4 mm, feet thickened by up to 0.6 mm.",
    ] {
        assert!(answer.text.contains(told), "{}", answer.text);
    }
    let text = lab.refuse("repair", json!({"project": id, "action": "fix"}));
    assert!(text.contains("found nothing to repair"), "{text}");
    check_pictures(&lab.succeed("check_print", json!({"project": id})), 0);
    lab.succeed("undo", json!({"project": id}));
    assert!(lab.recipe(&id).repairs.is_empty());

    // Where there is no repair, it advises the same as the check.
    lab.succeed("set_base", json!({"project": id, "name": "toppling"}));
    let answer = lab.succeed("check_print", json!({"project": id}));
    let (_, next) = answer.text.rsplit_once('\n').unwrap();
    let text = lab.refuse("repair", json!({"project": id, "action": "fix"}));
    assert!(next.contains("a wider rim") && text.ends_with(next), "{text}");
}

#[test]
fn a_repair_that_finds_nothing_changes_nothing() {
    let lab = Lab::new();
    let id = lab.project();
    let remove = |z: f32| json!({"project": id, "action": "remove", "at": [0, 8, z]});
    let text = lab.refuse("repair", remove(20.0));
    assert_eq!(text, "Nothing changed: there is no part thin enough to take off at [0, 8, 20].");
    let beside = json!({"project": id, "action": "remove", "at": [0, 11, 20]});
    let nearest = "at [0, 11, 20].\n[0, 11, 20] isn't on the surface. The nearest place on it is [0, 8, 20], 3 mm away.";
    let text = lab.refuse("repair", beside);
    assert!(text.ends_with(nearest), "{text}");
    assert!(lab.recipe(&id).repairs.is_empty());
    let answer = lab.succeed("repair", remove(60.0));
    assert!(answer.text.starts_with("Done: took off the thin part at [0, 8, 60]."), "{}", answer.text);
    assert_eq!(lock(&lab.workshop.made).len(), 4, "what was tried out isn't made again");

    // It can lose its effect later. Then nobody is told that it changed something.
    let changed = || lab.succeed("compare_with_photos", json!({"project": id})).text;
    assert!(changed().contains("Changed on purpose: 1 x thin part taken off, feet"), "{}", changed());
    lab.succeed("change_settings", json!({"project": id, "height_mm": 120}));
    assert!(changed().contains("Changed on purpose: feet"), "{}", changed());
    let note = "Repair 1 has no effect any more: there is no part thin enough to take off at [0, 13.7, 100].";
    assert!(changed().contains(note), "{}", changed());
}

#[test]
fn a_problem_is_only_repaired_on_the_figure_it_was_found_on() {
    let lab = Lab::new();
    let id = lab.project();
    let find = || {
        lab.succeed("check_print", json!({"project": id})).data["print_check"]["problems"][0]["id"].clone()
    };
    let old = find();
    lab.succeed("change_settings", json!({"project": id, "height_mm": 140}));
    let text = lab.refuse("repair", json!({"project": id, "action": "fix", "problem": old}));
    assert!(text.contains("call check_print again"), "{text}");
    assert_ne!(find(), old);
    lab.succeed("undo", json!({"project": id}));
    let answer = lab.succeed("repair", json!({"project": id, "action": "fix", "problem": old}));
    assert!(
        answer.text.contains("Print check (filament, 0.4 mm nozzle, measured to ±0.2 mm): passed."),
        "{}",
        answer.text
    );
    check_pictures(&answer, 1);
}

#[test]
fn a_repair_stays_in_its_place_when_the_figure_changes() {
    let lab = Lab::new();
    let id = lab.project();
    lab.succeed("change_settings", json!({"project": id, "turn": 90}));
    let smooth = json!({"project": id, "action": "smooth", "at": [0, 15, 39], "radius_mm": 7});
    let answer = lab.succeed("repair", smooth);
    assert!(!answer.text.contains("isn't on the surface"), "{}", answer.text);
    let Repair::Smooth { at, radius, strength } = lab.recipe(&id).repairs[0] else { panic!() };
    let place = vec3(at.x, at.y, at.z) * 70.0;
    assert!((place - vec3(15.0, 0.0, 35.0)).length() < 1e-3, "{place}");
    assert_eq!((radius, strength), (0.1, 0.5));
}

/// The exported files go to people who never call anything.
#[test]
fn only_answers_name_calls() {
    let lab = Lab::new();
    let id = lab.project();
    let answer = lab.succeed("set_base", json!({"project": id, "name": "raised"}));
    let note = "A part ends 2.2 mm above the base, such as a raised paw or a tail, at [0, 0, 74].";
    let call = "tip the figure, for example with change_settings(tip_lengthwise=5).";
    let with_call = format!("{note} If it should touch it, {call}\n");
    assert!(answer.text.contains(&with_call), "{}", answer.text);
    let answer = lab.succeed("export", json!({"project": id}));
    assert!(answer.text.contains(note) && !answer.text.contains("change_settings"), "{}", answer.text);
}

#[test]
fn a_place_beside_the_figure_means_the_nearest_one_on_it() {
    let lab = Lab::new();
    let id = lab.project();
    let smooth = json!({"project": id, "action": "smooth", "at": [17, 2, 39], "radius_mm": 7});
    let answer = lab.succeed("repair", smooth);
    let told = "Done: smoothed the surface with strength 0.5 around [15, 2, 39] with a reach of 7 mm.\n\
                [17, 2, 39] isn't on the surface. The nearest place on it is [15, 2, 39], 2 mm away.\n";
    assert!(answer.text.starts_with(told), "{}", answer.text);
    let look = |at: [f32; 3]| {
        lab.succeed("look", json!({"project": id, "close_up": {"at": at, "radius_mm": 6}})).text
    };
    assert!(look([0.0, 5.0, 74.0]).starts_with("Print check"));
    assert!(look([0.0, 3.0, 40.0]).starts_with("[0, 3, 40] isn't on the surface."));
    // Somebody may look at the base or the name on it.
    assert!(look([0.0, -12.0, 2.0]).starts_with("Print check"));
}

#[test]
fn thickening_a_place_again_adds_more() {
    let lab = Lab::new();
    let id = lab.project();
    let thicken = |amount: f32| {
        let place = json!([0, 8, 40]);
        lab.succeed(
            "repair",
            json!({"project": id, "action": "thicken", "at": place, "radius_mm": 5, "amount_mm": amount}),
        );
        let Some(Repair::Thicken { by_mm, .. }) = lab.recipe(&id).repairs.last().copied() else { panic!() };
        by_mm
    };
    assert_eq!([0.5, 1.0, 4.5].map(thicken), [0.5, 1.5, 5.0]);
}

#[test]
fn says_exactly_what_the_comparison_found() {
    let lab = Lab::new();
    let id = lab.project();
    let compare = |verdict| {
        *lock(&lab.workshop.verdict) = Some(verdict);
        // Another height makes another figure, so that it is compared anew.
        let height = lab.recipe(&id).height_mm + 1.0;
        lab.succeed("change_settings", json!({"project": id, "height_mm": height}));
        lab.succeed("compare_with_photos", json!({"project": id}))
    };
    let answer = compare(Verdict::Matches);
    let first = "Photo match: Seen from where the photo was taken, the outline matches to within 0.8 mm; depth and details inside the outline are not checked.\nPrint check";
    assert!(answer.text.starts_with(first), "{}", answer.text);
    check_pictures(&answer, 1);

    let answer = compare(Verdict::Differs);
    assert!(
        answer.text.contains("Photo match: Seen from where the photo was taken, the figure lacks 3.1 mm at [10, 0, 64]; depth and details inside the outline are not checked."),
        "{}",
        answer.text
    );
    let found = "- photo-1: the figure lacks 3.1 mm at [10, 0, 64]. Up to 0.8 mm could be an error of the measurement.\n";
    assert!(answer.text.contains(found), "{}", answer.text);
    let photo = &answer.data["photo_match"]["photos"][0];
    assert_eq!(
        (&photo["differences"][0]["size_mm"], &photo["measurement_error_mm"]),
        (&json!(3.1), &json!(0.8))
    );
    // What is missing lies beside the figure. The right half of the picture shows it all the same.
    let picture = image::open(&answer.pictures[0].file).unwrap().to_rgb8();
    let red = picture.enumerate_pixels().filter(|(_, _, pixel)| pixel.0 == [214, 60, 40]);
    assert!(red.filter(|(x, ..)| *x > picture.width() / 2).count() > 100);
    // Another model would make every repair useless. So whatever somebody asks, that comes first.
    let check = lab.succeed("check_print", json!({"project": id}));
    for answer in [&answer, &check] {
        let (_, next) =
            answer.text.split_once("\nNext: look at the places where the outline differs").unwrap();
        assert!(next.contains(" To go on without that: repair(action=\"fix\")"), "{}", answer.text);
    }
    assert!(!check.text.contains("- photo-1: "), "{}", check.text);

    // A part that the cut-out may have lost is told as a guess.
    lab.workshop.is_unsure.store(true, SeqCst);
    let answer = compare(Verdict::Matches);
    for told in [
        "the outline matches to within 0.8 mm, but the figure may lack 3.1 mm at [10, 0, 64], where the cut-out is unsure; depth",
        "- photo-1: the figure may lack 3.1 mm at [10, 0, 64]. Up to 0.8 mm could be an error of the measurement. Where the figure \"may\" differ, ",
        "so the cut-out may be wrong there. Look at these places in the picture.",
        "Next: repair(action=\"fix\")",
    ] {
        assert!(answer.text.contains(told), "{told}: {}", answer.text);
    }
    assert_eq!(answer.data["photo_match"]["photos"][0]["differences"][0]["is_sure"], false);
    let list = lab.succeed("list_projects", json!({})).text;
    assert!(list.ends_with("; the outline may differ from the photo by 3.1 mm."), "{list}");
    lab.workshop.is_unsure.store(false, SeqCst);

    for (verdict, word, why) in [
        (Verdict::NoFit, "no_fit", "the outline fits well from no side. "),
        (Verdict::SeveralPlaces, "several_places", "the outline fits about equally well "),
    ] {
        let answer = compare(verdict);
        let unclear = format!("Photo match: It is unclear from where the photo was taken, because {why}");
        assert!(answer.text.contains(&unclear), "{}", answer.text);
        assert_eq!(answer.data["photo_match"]["photos"][0]["verdict"], word);
    }

    lab.succeed("add_files", json!({"project": id, "files": [lab.cut_out()]}));
    let answer = compare(Verdict::Matches);
    assert!(
        answer
            .text
            .contains("Seen from where photo-1 was taken, the outline matches to within 0.8 mm; from where photo-2 was taken, the outline matches to within 0.6 mm; depth and details inside the outline are not checked."),
        "{}",
        answer.text
    );
    check_pictures(&answer, 2);

    // Too transparent to show anything.
    let glass = lab.picture(80, "glass.png", |_, _| 100);
    let answer = lab.succeed("add_files", json!({"project": id, "files": [glass]}));
    let problem = "Photo match: Not checked: the cut-out of photo-3 shows no subject.";
    assert!(answer.text.contains(problem), "{}", answer.text);
    // It stays known, and nobody is told to export yet.
    lab.succeed("change_settings", json!({"project": id, "method": "print-service"}));
    lab.succeed("repair", json!({"project": id, "action": "fix"}));
    let answer = lab.succeed("get_project", json!({"project": id}));
    let next = "Next: correct the cut-out of photo-3 (cut_out), so that the figure can be compared with it.";
    assert!(answer.text.contains(problem) && answer.text.ends_with(next), "{}", answer.text);
}

/// Neither the outline nor the answer changes when only something changes that no photo shows.
#[test]
fn a_photo_says_the_same_however_the_figure_stands() {
    let lab = Lab::new();
    *lock(&lab.workshop.verdict) = Some(Verdict::Differs);
    let id = lab.project();
    let compared = || lab.succeed("compare_with_photos", json!({"project": id})).text;
    let first = compared();
    assert!(first.contains("the figure lacks 3.1 mm at [10, 0, 64]"), "{first}");
    lock(&lab.workshop.compared).clear();
    lab.succeed("set_base", json!({"project": id, "name": "Luna", "height_mm": 6}));
    lab.succeed("repair", json!({"project": id, "action": "fix"}));
    lab.succeed("change_settings", json!({"project": id, "turn": 90}));
    assert!(lock(&lab.workshop.compared).is_empty(), "it was compared again");
    assert!(compared().contains("the figure lacks 3.1 mm at [0, 10, 66]"), "{}", compared());
    lab.succeed("repair", json!({"project": id, "action": "cut-flat", "amount_mm": 2}));
    assert!(!lock(&lab.workshop.compared).is_empty());
}

#[test]
fn a_photo_tells_which_side_should_face_the_viewer() {
    let lab = Lab::new();
    let id = lab.project();
    lab.succeed("change_settings", json!({"project": id, "turn": 30}));
    // The camera looks at the figure before it is turned. The advice is always a whole quarter, and an end of the figure only
    // if the photo shows that.
    for (side, from, hint) in
        [(-60.0, -30.0, None), (166.0, -164.0, Some("180")), (-100.0, -70.0, Some("90"))]
    {
        *lock(&lab.workshop.side) = side;
        let height = lab.recipe(&id).height_mm + 1.0;
        lab.succeed("change_settings", json!({"project": id, "height_mm": height}));
        let answer = lab.succeed("compare_with_photos", json!({"project": id}));
        let told =
            hint.map(|turn| format!("- photo-1 was taken from {from}°. With change_settings(turn={turn}), "));
        assert_eq!(answer.text.contains("was taken from"), told.is_some(), "{}", answer.text);
        assert!(answer.text.contains(&told.unwrap_or_default()), "{}", answer.text);
    }
}

#[test]
fn a_photo_tells_which_side_is_up() {
    let lab = Lab::new();
    *lock(&lab.workshop.roll) = 90.0;
    let id = lab.project();
    let answer = lab.succeed("compare_with_photos", json!({"project": id}));
    let next = "Next: turn the figure with change_settings(up=\"x\"), because that side is up in the photo.";
    assert!(answer.text.ends_with(next), "{}", answer.text);
    assert!(answer.text.contains("Another side is up in the photo."), "{}", answer.text);
    let list = lab.succeed("list_projects", json!({})).text;
    assert!(list.ends_with("; another side is up in the photo."), "{list}");
    // If nobody knows where the camera was, it tells nothing.
    *lock(&lab.workshop.verdict) = Some(Verdict::SeveralPlaces);
    let answer = lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    assert!(!answer.text.contains("up="), "{}", answer.text);
    // Nobody holds a camera quite straight.
    *lock(&lab.workshop.verdict) = None;
    *lock(&lab.workshop.roll) = 20.0;
    lab.succeed("change_settings", json!({"project": id, "up": "x"}));
    let answer = lab.succeed("compare_with_photos", json!({"project": id}));
    assert!(!answer.text.contains("up="), "{}", answer.text);
}

/// The outline of a figure that lies down fits a photo from the side if the camera is thought to look down on it.
#[test]
fn a_figure_seen_from_straight_above_may_lie_down() {
    let lab = Lab::new();
    *lock(&lab.workshop.tilt) = 80.0;
    let id = lab.project();
    let answer = lab.succeed("compare_with_photos", json!({"project": id}));
    let next = "Next: if the photo was taken from the side, the figure lies down. Then turn it with \
                change_settings(up=\"y\"). To go on without that: repair(action=\"fix\")";
    assert!(answer.text.contains(next), "{}", answer.text);
    let condition = "are not checked. It only fits a photo taken from straight above or below.";
    assert!(answer.text.contains(condition), "{}", answer.text);
}

#[test]
fn a_figure_that_would_topple_far_may_have_the_wrong_side_up() {
    let lab = Lab::new();
    let id = lab.succeed("create_project", json!({"name": "Luna", "files": [lab.model()]})).data["project"]
        .clone();
    let answer = lab.succeed("set_base", json!({"project": id, "name": "leaning"}));
    let next = "Next: look at the figure. If the wrong side is up, name the right one with up (change_settings). If it \
                leans on purpose, say so with change_settings(level=false).";
    assert!(answer.text.ends_with(next), "{}", answer.text);
    let on_purpose = lab.succeed("change_settings", json!({"project": id, "level": false}));
    assert!(on_purpose.text.contains("Next: repair(action=\"fix\")"), "{}", on_purpose.text);
    // A photo that shows the same side up answers the question, too.
    lab.succeed("undo", json!({"project": id}));
    let answer = lab.succeed("add_files", json!({"project": id, "files": [lab.cut_out()]}));
    assert!(answer.text.contains("Next: repair(action=\"fix\")"), "{}", answer.text);
}

#[test]
fn subjects_that_belong_to_the_figure_are_shown_and_compared() {
    let lab = Lab::new();
    let id = lab.project();
    // The first photo is a cut-out. What it hides stays hidden.
    let answer = lab.succeed("cut_out", json!({"project": id, "photo": "photo-1", "file": lab.cut_out()}));
    let picture = image::open(&answer.pictures[0].file).unwrap().to_rgb8();
    assert_eq!(picture.get_pixel(4, picture.height() - 4).0, [255; 3]);

    // This one was taken with a focal length of 50 mm. Nothing can be found in it, so the two subjects are made up.
    let photo = lab.folder.path().join("pair.jpg");
    let mut encoder = JpegEncoder::new(File::create(&photo).unwrap());
    let exif = b"II*\0\x08\0\0\0\x01\0\x69\x87\x04\0\x01\0\0\0\x1a\0\0\0\0\0\0\0\
                 \x01\0\x05\xa4\x03\0\x01\0\0\0\x32\0\0\0\0\0\0\0";
    encoder.set_exif_metadata(exif.to_vec()).unwrap();
    encoder.encode_image(&RgbImage::from_pixel(80, 80, Rgb([120, 90, 60]))).unwrap();
    lab.succeed("add_files", json!({"project": id, "files": [photo]}));
    let mut project = lab.engine.load(&id).unwrap();
    project.photos[1].subjects = vec![[10, 20, 20, 40], [50, 20, 20, 40]];
    for (number, left) in [(1, 10), (2, 50)] {
        let is_inside = |x, y| (left..left + 20).contains(&x) && (20..60).contains(&y);
        let shape = GrayImage::from_fn(80, 80, |x, y| Luma([if is_inside(x, y) { 255 } else { 0 }]));
        shape.save(lab.file(&id, "photos").join(project.photos[1].subject_file(number))).unwrap();
    }
    project.save(&lab.engine.folder(&id)).unwrap();

    let answer = lab.succeed("cut_out", json!({"project": id, "photo": "photo-2", "subjects": [2, 1, 2]}));
    assert!(answer.text.contains("picked subject 1, 2 of photo-2"), "{}", answer.text);
    let (mask, focal) = lock(&lab.workshop.compared)[1].clone();
    assert_eq!([(20, 40), (40, 40), (60, 40)].map(|(x, y)| mask.get_pixel(x, y).0[0]), [255, 0, 255]);
    assert_eq!(focal, Some(50.0));
    // All that belongs to the figure, then each subject alone. Everything else is faded.
    let picture = image::open(&answer.pictures[0].file).unwrap().to_rgb8();
    let side = picture.width() / 3;
    let is_clear = |cell, x| {
        let y = picture.height() - side / 2;
        picture.get_pixel(cell * side + x * side / 80, y).0[0] < 130
    };
    let shown = [0, 1, 2].map(|cell| [20, 40, 60].map(|x| is_clear(cell, x)));
    assert_eq!(shown, [[true, false, true], [true, false, false], [false, false, true]]);
}

#[test]
fn shows_the_figure_from_all_sides() {
    let lab = Lab::new();
    let id = lab.project();
    for input in [
        json!({}),
        json!({"from": [45]}),
        json!({"from": [0, 90, 180, 270]}),
        json!({"close_up": {"at": [10, 5, 11], "radius_mm": 6}}),
    ] {
        let mut input = input;
        input["project"] = id.clone().into();
        check_pictures(&lab.succeed("look", input), 1);
    }
    check_pictures(&lab.succeed("set_base", json!({"project": id, "shape": "round"})), 1);
    check_pictures(&lab.succeed("set_base", json!({"project": id, "name": "Luna"})), 2);
    let ten: Vec<_> = (0..10).collect();
    let text = lab.refuse("look", json!({"project": id, "from": ten}));
    assert!(text.contains("up to 9 directions"), "{text}");
}

#[test]
fn shows_a_raw_model_that_makes_no_figure() {
    let lab = Lab::new();
    let id = lab.project();
    lab.refuse("set_base", json!({"project": id, "name": "impossible"}));
    let answer = lab.succeed("look", json!({"project": id, "raw_model": true}));
    assert_eq!(answer.text, "This is model-1 as it came (luna.stl), with 12 triangles.");
    check_pictures(&answer, 1);
}

#[test]
fn says_what_is_missing() {
    let lab = Lab::new();
    let bello = lab.succeed("create_project", json!({"name": "Bello"})).data["project"].clone();
    let text = lab.refuse("look", json!({"project": bello}));
    assert!(text.contains("bello has no 3D model yet. make_drafts makes one from a photo"), "{text}");
    // A radius that makes no sense is refused before anything else is tried.
    let text = lab.refuse("look", json!({"project": bello, "close_up": {"at": [0, 0, 0], "radius_mm": 0}}));
    assert!(text.contains("between 0.5 mm and 300 mm"), "{text}");
    lab.succeed("add_files", json!({"project": bello, "files": [lab.model()]}));
    let text = lab.refuse("compare_with_photos", json!({"project": bello}));
    assert!(text.contains("There is no photo with a cut-out to compare with."), "{text}");
    let text = lab.refuse(
        "look",
        json!({"project": bello, "raw_model": true,
        "close_up": {"at": [0, 0, 0], "radius_mm": 5}}),
    );
    assert!(text.contains("only shown as a whole"), "{text}");
}

#[test]
fn tells_everything_about_a_project() {
    let lab = Lab::new();
    assert!(lab.succeed("list_projects", json!({})).text.contains("no projects yet"));
    let id = lab.project();
    lab.run_for(&Caller::agent("Claude Code"), "set_base", json!({"project": id, "name": "Luna"}), PATIENCE);
    lab.succeed("repair", json!({"project": id, "action": "smooth", "at": [0, 8, 39], "radius_mm": 7}));
    let photo = &lab.engine.load(&id).unwrap().photos[0];
    let photo = lab.file(&id, "photos").join(&photo.file);
    let photo = format!("Photos: photo-1 (luna.png, with a cut-out of its own, {}).", photo.display());
    lab.succeed("create_project", json!({"name": "Bello"}));
    let list = lab.succeed("list_projects", json!({}));
    let lines: Vec<_> = list.text.lines().collect();
    assert!(lines[0].starts_with("bello: \"Bello\", 70 mm high, last changed 2"), "{}", list.text);
    assert!(lines[0].ends_with(". No 3D model yet."), "{}", list.text);
    let state = "Print check NOT passed, 1 problem; the outline matches the photo to within 0.8 mm.";
    assert!(lines[1].starts_with("luna: ") && lines[1].ends_with(state), "{}", list.text);

    let answer = lab.succeed("get_project", json!({"project": id}));
    for part in [
        "Models: model-1 (luna.stl, in use).",
        &*photo,
        "Settings: 70 mm high, filament, 0.4 mm nozzle, turned to 0°, oval base of 4 mm (margin 5 mm, sink 1 mm) with \"Luna\" in script.",
        "Repairs:\n- smoothed the surface with strength 0.5 around [0, 8, 39] with a reach of 7 mm\nLast changes:",
        "wrote \"Luna\" on the base (Claude Code)",
        "added model-1, photo-1 (a person)",
        "Print check (filament, 0.4 mm nozzle, measured to ±0.2 mm): NOT passed, 1 problem.",
        "Photo match: Seen from where the photo was taken, the outline matches to within 0.8 mm; depth and details inside the outline are not checked.",
    ] {
        assert!(answer.text.contains(part), "{part}:\n{}", answer.text);
    }
    let repair = json!({"action": "smooth", "at": [0.0, 8.0, 39.0], "radius_mm": 7.0, "strength": 0.5});
    assert_eq!(answer.data["recipe"]["repairs"], json!([repair]));
    assert_eq!(answer.data["history"][2]["by"]["name"], "Claude Code");
    let answer = lab.succeed("get_project", json!({"project": "bello"}));
    assert_eq!(answer.data["recipe"]["repairs"], json!([]));
}

/// Agents pay for every word they read.
#[test]
fn a_long_history_is_told_in_part() {
    let lab = Lab::new();
    let id = lab.succeed("create_project", json!({"name": "Luna"})).data["project"].clone();
    for height in 21..=120 {
        lab.succeed("change_settings", json!({"project": id, "height_mm": height}));
    }
    lab.succeed("undo", json!({"project": id, "steps": 50}));
    let data = lab.succeed("get_project", json!({"project": id})).data;
    let history = data["history"].as_array().unwrap();
    assert!(history.len() <= 30 && data.to_string().len() < 6000, "{} changes", history.len());
    let undone = history.iter().filter(|change| change["undone"] == true).count();
    assert!(undone >= 10, "what can be brought back is there, too");
    assert_eq!(history[history.len() - undone - 1]["what"], "set the height to 70 mm", "the present state");
    assert_eq!((&data["can_undo"], &data["can_redo"]), (&json!(50), &json!(50)));
}
