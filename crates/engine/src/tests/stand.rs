//! How a figure stands, its base and the name on it: from the values that somebody sets to the answers.

use super::{
    served::{Served, serve},
    *,
};
use crate::project::Project;

struct Desk {
    lab: Lab,
    id: String,
}

impl Desk {
    fn new() -> Self {
        let lab = Lab::new();
        let id = lab.project();
        Self { lab, id }
    }

    fn input(&self, mut input: Value) -> Value {
        input["project"] = self.id.clone().into();
        input
    }

    fn run(&self, name: &str, input: Value) -> Answer {
        self.lab.succeed(name, self.input(input))
    }

    /// The first line of the answer.
    fn done(&self, name: &str, input: Value) -> String {
        self.run(name, input).text.lines().next().unwrap().into()
    }

    fn refuse(&self, name: &str, input: Value) -> String {
        self.lab.refuse(name, self.input(input))
    }

    fn base(&self) -> miniaturist_figure::Base {
        self.lab.recipe(&self.id).base
    }

    fn tips(&self) -> [f32; 2] {
        let placement = self.lab.recipe(&self.id).placement;
        [placement.tip_lengthwise, placement.tip_sideways]
    }

    fn changes(&self) -> usize {
        self.lab.engine.load(&self.id).unwrap().history.len()
    }
}

#[test]
fn each_call_is_one_step_with_its_own_words() {
    let desk = Desk::new();
    let steps = [
        ("change_settings", json!({"tip_lengthwise": 4}), "tipped the figure by 4° lengthwise"),
        (
            "change_settings",
            json!({"tip_lengthwise": -3.5, "tip_sideways": 2}),
            "tipped the figure by -3.5° lengthwise and 2° sideways",
        ),
        ("change_settings", json!({"level": true}), "set the figure on its feet"),
        ("change_settings", json!({"level": true, "tip_sideways": 1}), "tipped the figure by 1° sideways"),
        ("change_settings", json!({"tip_sideways": 0}), "took back how the figure was tipped by hand"),
        ("set_base", json!({"length_mm": 120, "width_mm": 50}), "made the base 120 x 50 mm"),
        ("set_base", json!({"length_mm": 100}), "made the base 100 mm long"),
        ("set_base", json!({"width_mm": 40.5}), "made the base 40.5 mm wide"),
        ("set_base", json!({"move_mm": [2, -1]}), "moved the base by [2, -1] mm"),
        ("set_base", json!({"move_mm": [0, 0]}), "put the base back under the feet"),
        (
            "set_base",
            json!({"name": "Luna", "letter_mm": 12}),
            "wrote \"Luna\" on the base, made the letters 12 mm high",
        ),
        ("set_base", json!({"name_length_mm": 40}), "made the name 40 mm long"),
        ("set_base", json!({"name_at_mm": [1, 2]}), "moved the name"),
        (
            "set_base",
            json!({"name_turn": 90}),
            "put the name at the edge, turned the name so that it reads from the right",
        ),
        (
            "set_base",
            json!({"name_turn": 30, "name_at_mm": [0, 3]}),
            "moved the name, turned the name so that it reads from 30°",
        ),
        ("set_base", json!({"relief_mm": 1.2}), "raised the name by 1.2 mm"),
        ("set_base", json!({"automatic": ["base"]}), "made the base automatic again"),
        (
            "set_base",
            json!({"automatic": ["name", "stand"], "relief_mm": 1}),
            "made the name automatic again, raised the name by 1 mm",
        ),
    ];
    let before = desk.changes();
    for (number, (name, input, words)) in steps.iter().enumerate() {
        assert_eq!(desk.done(name, input.clone()), format!("Done: {words}."), "{input}");
        assert_eq!(desk.changes(), before + number + 1);
        assert_eq!(desk.done(name, input.clone()), "Everything was already like that.", "{input}");
    }
    // Nothing is by hand any more but the relief.
    let expected =
        miniaturist_figure::Base { name: "Luna".into(), relief_mm: Some(1.0), ..Default::default() };
    assert_eq!((desk.base(), desk.tips()), (expected, [0.0; 2]));
    desk.run("undo", json!({"steps": 13}));
    assert_eq!((desk.base(), desk.tips()), (Default::default(), [0.0; 2]));
    desk.run("undo", json!({"steps": 3}));
    assert_eq!(desk.tips(), [-3.5, 2.0]);
}

#[test]
fn what_nobody_can_mean_is_refused() {
    let desk = Desk::new();
    let refuse = |name, input: Value, reason: &str| {
        let text = desk.refuse(name, input);
        assert!(text.contains(reason), "{text}");
    };
    refuse("change_settings", json!({"tip_lengthwise": 46}), "between -45 and 45 degrees, not 46");
    refuse("change_settings", json!({"tip_sideways": -46}), "between -45 and 45 degrees");
    refuse("set_base", json!({"length_mm": 9}), "between 10 and 500 mm");
    refuse("set_base", json!({"width_mm": 501}), "between 10 and 500 mm");
    refuse("set_base", json!({"move_mm": [0, 251]}), "between -250 and 250 mm");
    refuse("set_base", json!({"letter_mm": 9}), "There is no name on the base yet.");
    desk.run("set_base", json!({"name": "Luna"}));
    let changes = desk.changes();
    refuse("set_base", json!({"letter_mm": 1}), "The height of the letters has to be between");
    refuse("set_base", json!({"letter_mm": 101}), "and 100 mm, not 101");
    refuse("set_base", json!({"letter_mm": 9, "name_length_mm": 40}), "not both");
    refuse("set_base", json!({"name_turn": 181}), "between -180 and 180 degrees");
    refuse("set_base", json!({"name_at_mm": [-251, 0]}), "between -250 and 250 mm");
    refuse("set_base", json!({"relief_mm": 3.1}), "between 0.4 and 3 mm");
    let unknown = Operation::parse("set_base", desk.input(json!({"automatic": ["figure"]})));
    assert!(unknown.unwrap_err().contains("expected one of `stand`, `base`, `name`"));

    // The limits of a length are told as lengths, and both work.
    let refused = desk.lab.run("set_base", desk.input(json!({"name_length_mm": 1})));
    assert_eq!(
        (&refused.data["refusal"], &refused.data["name"]),
        (&json!("out_of_range"), &json!("name_length_mm"))
    );
    assert_eq!(desk.changes(), changes, "nothing was changed");
    for end in ["from", "to"] {
        desk.run("set_base", json!({"name_length_mm": refused.data[end]}));
    }
}

/// What somebody has asked for is refused. What was fine and can't be any more changes with the rest.
#[test]
fn earlier_values_follow_the_new_ones() {
    let desk = Desk::new();
    desk.run("set_base", json!({"name": "Luna", "letter_mm": 5, "sink_mm": 3}));
    let answer = desk.run("set_base", json!({"height_mm": 2}));
    assert_eq!(desk.base().sink_mm, 1.5);
    let told = "Done: made the base 2 mm high, so the figure now stands 1.5 mm deep.";
    assert!(answer.text.starts_with(told), "{}", answer.text);
    let smallest = |desk: &Desk| desk.lab.recipe(&desk.id).smallest_letters().unwrap().unwrap();
    // A print service needs larger letters than a fine nozzle.
    desk.run("change_settings", json!({"method": "print-service"}));
    assert_eq!(desk.base().letter_mm, Some(smallest(&desk).max(5.0)));
    desk.run("set_base", json!({"letter_mm": smallest(&desk), "font": "sans"}));
    desk.run("set_base", json!({"font": "script"}));
    assert_eq!(desk.base().letter_mm.unwrap().max(smallest(&desk)), desk.base().letter_mm.unwrap());
}

#[test]
fn another_model_stands_by_itself() {
    let desk = Desk::new();
    desk.run("change_settings", json!({"tip_lengthwise": 5, "level": false}));
    desk.run("set_base", json!({"move_mm": [3, 0], "length_mm": 90, "name": "Luna", "name_turn": 90}));
    desk.run("add_files", json!({"files": [desk.lab.model_of(21.0)]}));
    let recipe = desk.lab.recipe(&desk.id);
    assert_eq!((desk.tips(), recipe.placement.level, recipe.base.move_mm), ([0.0; 2], true, [0.0; 2]));
    // These belong to the base and not to the shape of the figure.
    assert_eq!((recipe.base.length_mm, recipe.base.name_turn), (Some(90.0), Some(90.0)));
}

#[test]
fn names_of_earlier_projects_stay_in_front() {
    let desk = Desk::new();
    desk.run("set_base", json!({"name": "Luna"}));
    desk.run("set_base", json!({"name": ""}));
    let file = desk.lab.file(&desk.id, "project.json");
    let mut project: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    project["format"] = 3.into();
    for change in project["history"].as_array_mut().unwrap() {
        let base = change["state"]["recipe"]["base"].as_object_mut().unwrap();
        for new in ["length_mm", "width_mm", "move_mm", "letter_mm", "name_turn", "name_at_mm", "relief_mm"] {
            base.remove(new);
        }
        let placement = change["state"]["recipe"]["placement"].as_object_mut().unwrap();
        ["tip_lengthwise", "tip_sideways"].iter().for_each(|new| drop(placement.remove(*new)));
    }
    fs::write(&file, project.to_string()).unwrap();
    let turns: Vec<_> = {
        let project = Project::load(&desk.lab.engine.folder(&desk.id)).unwrap();
        project.history.iter().map(|change| change.state.recipe.base.name_turn).collect()
    };
    assert_eq!(turns, [None, None, Some(0.0), None]);
    // Nobody has turned the name, so nobody is told so.
    let history = desk.run("get_project", json!({})).data["history"].clone();
    assert_eq!(history[2]["changed"], json!({"base": {"name": "Luna"}}));
}

#[test]
fn a_foot_in_the_air_is_told_and_cured_with_the_rest() {
    let desk = Desk::new();
    let tipped = desk.run("change_settings", json!({"tip_lengthwise": 16}));
    let told = ": 1 foot hangs 4.5 mm above the base, at [10, 0, 7.5]. The repair \"fix\" would set the figure on its feet.\n";
    assert!(tipped.text.contains(told), "{}", tipped.text);
    assert!(!tipped.text.contains("All feet stand"), "{}", tipped.text);
    assert_eq!(tipped.data["next"][0]["next"], "fit");
    assert_eq!(tipped.data["next"][0]["part"], "stand");
    let problem = &tipped.data["print_check"]["problems"][0];
    assert_eq!(
        (&problem["problem"], &problem["severity"], &problem["repair"]),
        (&json!("foot_hangs"), &json!("fails"), &json!({"action": "fit", "part": "stand"}))
    );
    let standing = &tipped.data["standing"];
    assert_eq!(
        (&standing["feet"][1]["state"], &standing["feet"][1]["gap_mm"]),
        (&json!("hangs"), &json!(4.5))
    );
    assert_eq!(standing["by_hand"], json!(["stand"]));

    // Only this problem, and then all of them. Both are one step.
    let changes = desk.changes();
    let one = desk.run("repair", json!({"action": "fix", "problem": problem["id"]}));
    assert!(one.text.starts_with("Done: set the figure on its feet.\n"), "{}", one.text);
    assert_eq!((desk.tips(), desk.changes()), ([0.0; 2], changes + 1));
    assert!(desk.lab.recipe(&desk.id).repairs.is_empty());
    desk.run("undo", json!({}));
    desk.run("set_base", json!({"move_mm": [14, 0], "sink_mm": 2}));
    let all = desk.run("repair", json!({"action": "fix"}));
    let words = "Done: set the figure on its feet, made the base fit, made it 0.4 mm thicker";
    assert!(all.text.starts_with(words), "{}", all.text);
    assert_eq!(all.data["repaired"], json!({"count": 3, "later": 0}));
    assert_eq!((desk.tips(), desk.base().move_mm, desk.base().sink_mm), ([0.0; 2], [0.0; 2], 2.0));
    assert!(all.data["print_check"]["passed"] == true && all.text.contains("All feet stand on the base."));
    desk.run("undo", json!({}));
    assert_eq!((desk.tips(), desk.lab.recipe(&desk.id).repairs.len()), ([16.0, 0.0], 0));
}

/// Whoever tips a figure on purpose can export it like that.
#[test]
fn a_tilt_on_purpose_can_stay() {
    let desk = Desk::new();
    let steps = desk.run("change_settings", json!({"tip_sideways": -16})).data["next"].clone();
    let names: Vec<_> = steps.as_array().unwrap().iter().map(|step| step["next"].clone()).collect();
    assert_eq!(names, ["fit", "fix"]);
    assert!(desk.run("export", json!({})).data["files"][0].as_str().unwrap().contains("not-passed"));
}

#[test]
fn a_name_over_the_edge_and_a_base_beside_the_feet_are_told() {
    let desk = Desk::new();
    let far = desk.run("set_base", json!({"name": "Luna", "name_at_mm": [0, -16.2]}));
    let told = ": the name reaches 4.2 mm over the edge, and that part is cut off, at [0, -16.2, 4]. ";
    assert!(far.text.contains(told), "{}", far.text);
    let beside = desk.run("set_base", json!({"move_mm": [18, 0]}));
    assert!(beside.text.contains(": 1 foot reaches 8 mm over the edge of the base, at "), "{}", beside.text);
    assert!(!beside.text.contains("All feet stand"), "{}", beside.text);
    let check = desk.run("check_print", json!({})).text;
    for cure in ["The repair \"fix\" would make the base fit.", "The repair \"fix\" would make the name fit."]
    {
        assert!(check.contains(cure), "{check}");
    }

    // A base under no foot is saved, so that somebody can move it back.
    let off = desk.lab.run("set_base", desk.input(json!({"move_mm": [60, 0]})));
    assert_eq!((off.failed, &off.data["refusal"]), (true, &json!("off_base")), "{}", off.text);
    let told = "No foot stands on the base like that. set_base(automatic=[\"base\"]) puts the base back under the feet.";
    assert!(off.text.contains(told), "{}", off.text);
    assert_eq!(desk.base().move_mm, [60.0, 0.0]);
    let settings = desk.run("get_project", json!({})).text;
    let told =
        "(margin 5 mm, sink 1 mm, moved by [60, 0] mm) with \"Luna\" in script, its middle at [0, -16.2] mm.";
    assert!(settings.contains(told), "{settings}");
    desk.run("set_base", json!({"automatic": ["base"]}));
}

#[test]
fn a_cut_holds_how_the_figure_was_tipped() {
    let desk = Desk::new();
    desk.run("change_settings", json!({"tip_lengthwise": 10}));
    desk.run("repair", json!({"action": "cut-flat", "amount_mm": 2}));
    assert_eq!(desk.tips(), [0.0; 2]);
    let Repair::CutFlat { up: Some(_), .. } = desk.lab.recipe(&desk.id).repairs[0] else { panic!() };
}

/// What the browser asks while somebody drags.
fn what_if(served: &Served, operation: &str, input: &Value) -> Value {
    let question = json!({"operation": operation, "input": input}).to_string();
    let answer = served.ask("POST /api/what-if", question.as_bytes());
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

#[test]
fn a_trial_says_the_same_as_the_change_and_changes_nothing() {
    let Desk { lab, id } = Desk::new();
    let served = serve(lab);
    for (operation, input) in [
        ("set_base", json!({"project": id, "name": "Luna", "name_at_mm": [0, -16], "name_turn": 45})),
        ("set_base", json!({"project": id, "length_mm": 60, "move_mm": [18, 0], "sink_mm": 2})),
        ("change_settings", json!({"project": id, "tip_lengthwise": 16, "turn": 90})),
        ("set_base", json!({"project": id, "automatic": ["stand", "base"]})),
    ] {
        let file = served.lab.file(&id, "project.json");
        let before = fs::read(&file).unwrap();
        let trial = what_if(&served, operation, &input);
        assert_eq!(fs::read(&file).unwrap(), before);
        let shown = served.lab.engine.known(&id, &served.lab.engine.load(&id).unwrap()).unwrap().facts.stand;
        let after = served.lab.succeed(operation, input);
        assert_eq!(trial["standing"], after.data["standing"]);
        let problems = after.data["print_check"]["problems"].as_array().unwrap();
        let of_standing = problems.iter().filter(|problem| problem["repair"]["action"] == "fit");
        let kinds: Vec<_> = of_standing.map(|problem| problem["problem"].clone()).collect();
        let tried: Vec<_> =
            trial["problems"].as_array().unwrap().iter().map(|it| it["problem"].clone()).collect();
        assert_eq!(tried, kinds);
        assert!(kinds.iter().all(Value::is_string), "{kinds:?}");
        let way: Vec<f32> =
            trial["way"].as_array().unwrap().iter().map(|it| it.as_f64().unwrap() as f32).collect();
        let way = Affine3A::from_cols_array(&way.try_into().unwrap());
        let now = served.lab.engine.known(&id, &served.lab.engine.load(&id).unwrap()).unwrap().facts.stand;
        let place = vec3(12.0, 4.0, 30.0);
        let moved = way.transform_point3(shown.way().transform_point3(place));
        assert!(moved.distance(now.way().transform_point3(place)) < 1e-3, "{moved}");
    }
}

#[test]
fn a_trial_tells_a_refusal_and_works_after_a_start() {
    let Desk { lab, id } = Desk::new();
    // Nothing is in memory any more.
    let served = serve(lab.restart());
    let off = what_if(&served, "set_base", &json!({"project": id, "move_mm": [60, 0]}));
    assert_eq!((&off["refusal"], &off["standing"]), (&json!({"refusal": "off_base"}), &Value::Null));
    let far = what_if(&served, "change_settings", &json!({"project": id, "tip_sideways": 50}));
    assert_eq!(far["refusal"]["name"], "tip_sideways");
    let missing = what_if(&served, "set_base", &json!({"project": "bello", "move_mm": [1, 0]}));
    assert_eq!(missing["refusal"], json!({"refusal": "no_project"}));

    let nothing = json!({"standing": null, "problems": [], "way": null, "refusal": null});
    let moved = json!({"project": id, "move_mm": [1, 0]});
    assert_ne!(what_if(&served, "set_base", &moved), nothing);
    // That would be another body.
    let larger = json!({"project": id, "height_mm": 90});
    assert_eq!(what_if(&served, "change_settings", &larger), nothing);

    for (operation, input) in [("undo", json!({"project": id})), ("set_base", json!({"height": 3}))] {
        let question = json!({"operation": operation, "input": input}).to_string();
        assert_eq!(served.ask("POST /api/what-if", question.as_bytes()).status, 400, "{operation}");
    }
}
