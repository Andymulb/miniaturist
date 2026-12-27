//! Work in the background: patience, several agents at once, faults, and the cache.

use super::*;
use crate::project::Project;

const SOON: Duration = Duration::from_millis(50);

#[test]
fn an_answer_that_takes_long_can_be_waited_for() {
    let lab = Lab::new();
    let id = lab.project();
    lab.workshop.is_slow.store(true, SeqCst);
    let input = json!({"project": id, "height_mm": 80});
    let work = lab.begin("change_settings", input, 80.0);
    let answer = lab.run_for(&Caller::agent("Claude Code"), "wait", json!({"work": work}), SOON);
    assert!(!answer.failed);
    assert!(answer.text.starts_with("Done: set the height to 80 mm."), "{}", answer.text);
    assert!(answer.text.contains("Still working: closing the model to a solid body."), "{}", answer.text);
    assert_eq!(answer.data["work"], work);
    let project = lab.succeed("get_project", json!({"project": id}));
    assert_eq!(project.data["work"], work);
    let repair = json!({"project": id, "action": "cut-flat", "amount_mm": 1});
    let repair = lab.run_for(&Caller::agent("Codex"), "repair", repair, SOON);
    assert_eq!(repair.data["project"], id);
    lab.succeed("cancel", json!({"work": repair.work}));

    let again = lab.run_for(&Caller::agent("Claude Code"), "wait", json!({"work": work}), SOON);
    assert_eq!(again.work.as_deref(), Some(&*work));
    lab.workshop.is_slow.store(false, SeqCst);
    let done = lab.succeed("wait", json!({"work": work}));
    assert!(
        done.text
            .contains("Print check (filament, 0.4 mm nozzle, measured to ±0.2 mm): NOT passed, 1 problem."),
        "{}",
        done.text
    );
    assert_eq!(lab.succeed("wait", json!({"work": work})), done, "the answer stays available");
}

#[test]
fn a_change_replaces_unfinished_work() {
    let lab = Lab::new();
    let id = lab.project();
    lab.workshop.is_slow.store(true, SeqCst);
    let change = |height: f32, by: &str| {
        lab.run_for(&Caller::agent(by), "change_settings", json!({"project": id, "height_mm": height}), SOON)
            .work
            .unwrap()
    };
    let first = change(80.0, "Claude Code");
    let second = change(90.0, "Codex");
    until(|| lock(&lab.workshop.begun).contains(&90.0));
    lab.workshop.is_slow.store(false, SeqCst);
    let first = lab.succeed("wait", json!({"work": first}));
    let second = lab.succeed("wait", json!({"work": second}));
    assert!(first.text.contains("Meanwhile, the project was changed again."), "{}", first.text);
    assert_eq!(first.data, second.data, "both hear about the figure as it is now");
    assert_eq!(*lock(&lab.workshop.made), [70.0, 90.0], "the figure of 80 mm was never finished");
}

#[test]
fn an_agent_hears_once_that_the_person_has_changed_something() {
    let lab = Lab::new();
    let id = lab.project();
    let hears = |by: &str, name: &str| {
        let answer = lab.run_for(&Caller::agent(by), name, json!({"project": id}), PATIENCE);
        assert!(!answer.failed, "{answer:?}");
        answer
            .text
            .ends_with("Meanwhile, a person has changed this project. get_project lists the last changes.")
    };
    assert!(!hears("Codex", "look"), "it hasn't known the figure before");
    lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    // Taking it back leaves nothing in the history that an agent could find there.
    lab.succeed("undo", json!({"project": id}));
    assert!(hears("Codex", "check_print"));
    assert!(!hears("Codex", "look"));
    assert!(!hears("Claude Code", "look"));
    let lower = json!({"project": id, "height_mm": 60});
    lab.run_for(&Caller::agent("Codex"), "change_settings", lower, PATIENCE);
    assert!(!hears("Claude Code", "look"), "that was no person");
}

#[test]
fn two_agents_can_change_the_same_project_at_once() {
    let lab = Lab::new();
    let id = lab.project();
    std::thread::scope(|scope| {
        for (by, setting) in [("Claude Code", "turn"), ("Codex", "height_mm")] {
            let (lab, id) = (&lab, &id);
            scope.spawn(move || {
                for step in 1..=10 {
                    let input = json!({"project": id, setting: 100 + step});
                    let answer = lab.run_for(&Caller::agent(by), "change_settings", input, PATIENCE);
                    assert!(!answer.failed, "{answer:?}");
                }
            });
        }
    });
    let project = lab.engine.load(&id).unwrap();
    assert_eq!(project.history.len(), 22, "no change got lost");
    let recipe = &project.state().recipe;
    assert_eq!((recipe.placement.turn, recipe.height_mm), (110.0, 110.0));
    assert_eq!(project.history.iter().filter(|change| change.by == Caller::agent("Codex")).count(), 10);
}

#[test]
fn a_fault_ends_only_its_own_work() {
    let lab = Lab::new();
    let id = lab.project();
    let answer = lab.refuse("set_base", json!({"project": id, "name": "panic"}));
    assert!(answer.starts_with("Done: wrote \"panic\" on the base."), "{answer}");
    assert!(
        answer.contains("The app made a mistake") && answer.contains("a fault in the workshop"),
        "{answer}"
    );
    lab.succeed("undo", json!({"project": id}));
    lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
}

#[test]
fn says_why_no_figure_comes_out() {
    let lab = Lab::new();
    let id = lab.project();
    let answer = lab.refuse("set_base", json!({"project": id, "name": "impossible"}));
    assert!(answer.contains("No figure comes out of it: There is no room for this name"), "{answer}");
    assert!(answer.contains("undo takes the last change back"), "{answer}");
}

#[test]
fn work_can_be_stopped() {
    let lab = Lab::new();
    let id = lab.project();
    lab.workshop.is_slow.store(true, SeqCst);
    let input = json!({"project": id, "height_mm": 80});
    let work = lab.begin("change_settings", input, 80.0);
    let stopped = lab.succeed("cancel", json!({"work": work}));
    assert_eq!(stopped.data["stopped"], true);
    assert_eq!(stopped.text, "Done: set the height to 80 mm.\nThis work was stopped before it was finished.");
    assert_eq!(lab.refuse("wait", json!({"work": work})), stopped.text);
    assert_eq!(lab.succeed("cancel", json!({"work": work})).data["stopped"], false);
    lab.workshop.is_slow.store(false, SeqCst);
    lab.succeed("check_print", json!({"project": id}));
    assert_eq!(lab.recipe(&id).height_mm, 80.0);
    let answer = lab.refuse("wait", json!({"work": "work-1"}));
    assert!(answer.contains("There is no work \"work-1\""), "{answer}");
}

/// Because of a fault in the 3D part, a step could go on for ever and never look whether it was stopped.
#[test]
fn endless_work_is_in_the_way_only_until_it_is_stopped() {
    let lab = Lab::new();
    let id = lab.project();
    let run = |name, input| lab.run_for(&Caller::agent("Codex"), name, input, SOON).work.unwrap();
    let endless = run("set_base", json!({"project": id, "name": "endless"}));
    until(|| lock(&lab.workshop.begun).len() == 2);
    let undo = run("undo", json!({"project": id}));
    until(|| lab.recipe(&id).base.name.is_empty());
    let look = run("look", json!({"project": id}));
    let project = lab.succeed("get_project", json!({"project": id}));
    assert_eq!(project.data["work"], endless, "everybody hears what is in the way");

    lab.succeed("cancel", json!({"work": endless}));
    let answer = lab.succeed("wait", json!({"work": undo}));
    assert!(answer.text.starts_with("Undone: wrote \"endless\" on the base"), "{}", answer.text);
    lab.succeed("wait", json!({"work": look}));
    lab.succeed("delete_project", json!({"project": id}));
}

/// Whoever hears that work was stopped can rely on it.
#[test]
fn stopped_work_changes_nothing_afterwards() {
    let lab = Lab::new();
    let id = lab.project();
    let mut late = String::new();
    let other = lab.engine.works.add("change_settings", &Caller::Person).unwrap();
    let change = |_: &mut Project| {
        let input = json!({"project": id, "height_mm": 80});
        late = lab.run_for(&Caller::agent("Codex"), "change_settings", input, SOON).work.unwrap();
        lab.succeed("cancel", json!({"work": late}));
        Ok(())
    };
    // The late change has to wait for this one and is stopped meanwhile.
    lab.engine.update(&id, &other, change).unwrap();
    let late = lab.engine.works.find(&late).unwrap();
    // Its thread has let go of it.
    until(|| Arc::strong_count(&late) == 2);
    assert_eq!(lab.recipe(&id).height_mm, 70.0);
}

#[test]
fn answers_are_forgotten_after_a_while() {
    let lab = Lab::with_times(Times { answers: SOON, ..Times::default() });
    let id = lab.project();
    lab.workshop.is_slow.store(true, SeqCst);
    let work = lab
        .run_for(&Caller::agent("Codex"), "check_print", json!({"project": id}), Duration::ZERO)
        .work
        .unwrap();
    lab.workshop.is_slow.store(false, SeqCst);
    lab.succeed("wait", json!({"work": work}));
    sleep(2 * SOON);
    lab.succeed("check_print", json!({"project": id}));
    lab.refuse("wait", json!({"work": work}));
}

#[test]
fn old_figures_come_from_the_cache() {
    let lab = Lab::new();
    let id = lab.project();
    for height in 71..85 {
        lab.succeed("change_settings", json!({"project": id, "height_mm": height}));
    }
    let made = lock(&lab.workshop.made).len();
    assert_eq!(made, 15);
    let kept = fs::read_dir(lab.file(&id, "cache")).unwrap().flatten().filter(|it| it.path().is_dir());
    assert_eq!(kept.count(), 3);

    let before = lab.succeed("undo", json!({"project": id, "steps": 2}));
    let lab = lab.restart();
    let after = lab.succeed("check_print", json!({"project": id}));
    assert_eq!(after.data, before.data);
    assert_eq!(lock(&lab.workshop.made).len(), made, "nothing was made again");

    // The cache may be deleted at any time.
    fs::remove_dir_all(lab.file(&id, "cache")).unwrap();
    let lab = lab.restart();
    assert_eq!(lab.succeed("check_print", json!({"project": id})).data, before.data);
    assert_eq!(lock(&lab.workshop.made).len(), made + 1);
    // Even while the engine runs and has the figure in its memory.
    fs::remove_dir_all(lab.file(&id, "cache")).unwrap();
    lab.succeed("check_print", json!({"project": id}));
    let list = lab.succeed("list_projects", json!({}));
    assert!(list.text.contains("Print check NOT passed"), "{}", list.text);
}

#[test]
fn a_deleted_project_leaves_nothing_to_its_successor() {
    let lab = Lab::new();
    let id = lab.project();
    lab.succeed("delete_project", json!({"project": id}));
    assert!(!lab.engine.folder(&id).exists());
    let answer = lab.refuse("get_project", json!({"project": id}));
    assert!(answer.contains("There is no project"), "{answer}");
    let answer = lab.succeed("create_project", json!({"name": "Luna", "files": [lab.model_of(25.0)]}));
    assert_eq!(
        (&answer.data["project"], &answer.data["print_check"]["size_with_base_mm"][0]),
        (&json!(id), &json!(45.0))
    );
}
