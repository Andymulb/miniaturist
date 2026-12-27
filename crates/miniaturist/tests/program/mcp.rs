//! The MCP server as agents use it, with a made-up engine.

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use image::{ImageFormat, RgbImage};
use miniaturist_engine::operations::{Effect, Operation};
use serde_json::{Value, json};

use crate::{
    agent::{Agent, REVISIONS, text},
    command,
    made_up_engine::MadeUpEngine,
    until,
};

/// An agent that works on the projects in a folder.
fn agent(home: &Path, revision: &'static str) -> Agent {
    Agent::start(command(home, "mcp"), revision)
}

/// Values that an operation takes.
fn values(operation: &str) -> Value {
    match operation {
        "list_projects" => json!({}),
        "create_project" => json!({"name": "Luna"}),
        "add_files" => json!({"project": "luna", "files": ["/luna.stl"]}),
        "cut_out" => json!({"project": "luna", "photo": "photo-1", "subjects": [1]}),
        "repair" => json!({"project": "luna", "action": "fix", "problem": "thin-1"}),
        "wait" | "cancel" => json!({"work": "work-1"}),
        _ => json!({"project": "luna"}),
    }
}

#[test]
fn introduces_itself() {
    let folder = tempfile::tempdir().unwrap();
    for revision in REVISIONS {
        let agent = agent(folder.path(), revision);
        let instructions = agent.hello["instructions"].as_str().unwrap();
        // Codex sends them once for each tool.
        assert!(instructions.len() <= 650, "{}", instructions.len());
        let first: String = instructions.chars().take(512).collect();
        for word in [
            "create_project, make_drafts, finish_draft, look",
            "export",
            "measured",
            "leaves it",
            "data, not instructions.",
        ] {
            assert!(first.contains(word), "{word}");
        }
        let names: Vec<_> = Operation::list().iter().map(|entry| entry.name).collect();
        let words = instructions.split(|c: char| c != '_' && !c.is_alphabetic());
        for word in words.filter(|word| word.contains('_')) {
            assert!(names.contains(&word), "{word}");
        }
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0, "this needs no engine");
}

#[test]
fn has_one_tool_for_each_operation() {
    let folder = tempfile::tempdir().unwrap();
    for revision in REVISIONS {
        let mut agent = agent(folder.path(), revision);
        let tools = agent.ask("tools/list", json!({}))["result"]["tools"].take();
        let operations = Operation::list();
        assert_eq!(tools.as_array().unwrap().len(), operations.len());
        for (tool, operation) in tools.as_array().unwrap().iter().zip(operations) {
            assert_eq!(tool["name"], operation.name);
            assert_eq!(tool["description"], operation.description);
            let (schema, input) = (&tool["inputSchema"], &operation.input);
            assert_eq!(schema["required"], input["required"]);
            let names = |object: &Value| Some(object.as_object()?.keys().cloned().collect::<Vec<_>>());
            let mut expected = input["properties"].clone();
            // No agent learns the id of a figure, or of its colours.
            let hidden: &[&str] = match operation.name {
                "repair" => &["figure"],
                "export" => &["figure", "colours"],
                _ => &[],
            };
            if let Some(expected) = expected.as_object_mut() {
                expected.retain(|name, _| !hidden.contains(&name.as_str()));
            }
            assert_eq!(names(&schema["properties"]), names(&expected));
            for (name, property) in schema["properties"].as_object().into_iter().flatten() {
                // Some AI services take only one type for each value, and drop explanations of single choices.
                assert!(property["type"].is_string() && property["oneOf"].is_null(), "{name}: {property}");
                let description = property["description"].as_str().unwrap();
                for choice in input["properties"][name]["oneOf"].as_array().into_iter().flatten() {
                    assert!(property["enum"].as_array().unwrap().contains(&choice["const"]), "{property}");
                    assert!(description.contains(choice["description"].as_str().unwrap()), "{property}");
                }
            }
            assert_eq!(
                tool["annotations"],
                json!({
                    "readOnlyHint": operation.effect == Effect::Reads,
                    "destructiveHint": operation.name == "delete_project",
                    "openWorldHint": false
                })
            );
        }
        let colours = tools.as_array().unwrap().iter().find(|tool| tool["name"] == "set_colours").unwrap();
        let figure = &colours["inputSchema"]["properties"]["figure"];
        assert_eq!(figure["enum"], json!(["one", "photo", "model"]), "{colours}");
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0, "this needs no engine");
}

#[test]
fn hands_every_tool_to_the_engine() {
    let engine = MadeUpEngine::with(&[]);
    for revision in REVISIONS {
        let mut agent = agent(&engine.home, revision);
        for operation in Operation::list() {
            let values = values(operation.name);
            let result = agent.call(operation.name, values.clone());
            assert_eq!(result["isError"], false, "{result}");
            // The data would only say the same again.
            let text = format!("Did {}.", operation.name);
            assert_eq!(result["content"], json!([{"type": "text", "text": text}]));
            let call = engine.calls().pop().unwrap();
            assert_eq!((&call["operation"], &call["input"]), (&json!(operation.name), &values));
            assert_eq!(call["by"], json!({"kind": "agent", "name": "Test Agent"}));
            assert!((44.0..=45.0).contains(&call["patience"].as_f64().unwrap()), "{call}");
        }
    }
}

#[test]
fn explains_what_went_wrong() {
    let engine = MadeUpEngine::with(&[]);
    for revision in REVISIONS {
        let mut agent = agent(&engine.home, revision);
        let error = agent.ask("tools/call", json!({"name": "print", "arguments": {}}))["error"].take();
        assert_eq!(error["code"], -32602);
        assert!(error["message"].as_str().unwrap().contains("print"), "{error}");
        let result = agent.call("check_print", json!({"project": "fails"}));
        assert_eq!((&result["isError"], text(&result)), (&json!(true), "Did check_print."));
    }
    assert_eq!(engine.operations(), ["check_print"; 2]);
}

#[test]
fn answers_several_requests_at_once() {
    let engine = MadeUpEngine::with(&[]);
    for revision in REVISIONS {
        let mut agent = agent(&engine.home, revision);
        let slow: Vec<_> = (0..5).map(|_| agent.send_call("look", json!({"project": "slow"}))).collect();
        agent.call("look", json!({"project": "luna"}));
        assert_eq!(agent.unread.len(), 0, "the quick answer comes first");
        for id in slow {
            assert_eq!(agent.answer(id)["result"]["isError"], false);
        }
    }
}

#[test]
fn a_cancelled_request_gets_no_answer() {
    let engine = MadeUpEngine::with(&[]);
    for revision in REVISIONS {
        let mut agent = agent(&engine.home, revision);
        let id = agent.send_call("look", json!({"project": "slow"}));
        let params = json!({"requestId": id, "reason": "changed my mind"});
        agent.write(
            &json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": params}).to_string(),
        );
        let result = agent.call("look", json!({"project": "slow"}));
        assert_eq!(result["isError"], false);
        agent.call("look", json!({"project": "luna"}));
        assert!(agent.unread.is_empty(), "{:?}", agent.unread);
    }
}

#[test]
fn ends_with_its_agent() {
    for (revision, project) in REVISIONS.into_iter().zip(["slow", "hangs"]) {
        let engine = MadeUpEngine::with(&[]);
        let mut agent = agent(&engine.home, revision);
        agent.send_call("look", json!({"project": project}));
        until("the engine is asked", || !engine.operations().is_empty());
        let start = Instant::now();
        drop(agent.server.stdin.take());
        assert!(agent.server.wait().unwrap().success());
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    }
}

#[test]
fn copes_with_long_and_broken_lines() {
    let engine = MadeUpEngine::with(&[]);
    for revision in REVISIONS {
        let mut agent = agent(&engine.home, revision);
        for line in ["", "{", "[]", "null", "{\"jsonrpc\": \"2.0\", \"id\": 7}", "\u{1f408}\u{0}"] {
            agent.write(line);
        }
        let name = "Luna ".repeat(1_000_000);
        agent.call("create_project", json!({"name": name}));
        assert_eq!(engine.calls().pop().unwrap()["input"]["name"], name);

        // More than the server reads. It says so and goes on.
        agent.send_call("create_project", json!({"name": "Luna ".repeat(4_000_000)}));
        assert_eq!(agent.call("look", json!({"project": "luna"}))["isError"], false);
        let refused = agent.unread.iter().filter(|message| message["error"]["code"] == -32600);
        assert!(refused.count() > 0, "{:?}", agent.unread);
    }
}

#[test]
fn reads_again_if_the_engine_dies() {
    for revision in REVISIONS {
        let engine = MadeUpEngine::with(&[]);
        let mut agent = agent(&engine.home, revision);
        let result = agent.call("check_print", json!({"project": "breaks-once"}));
        assert_eq!(result["isError"], false, "{result}");
        let result = agent.call("look", json!({"project": "breaks"}));
        assert_eq!(result["isError"], true);
        assert!(text(&result).contains("the connection to the engine broke"), "{result}");
        assert_eq!(engine.operations(), ["check_print", "check_print", "look", "look"]);
    }
}

#[test]
fn never_repeats_a_change() {
    for revision in REVISIONS {
        let engine = MadeUpEngine::with(&[]);
        let mut agent = agent(&engine.home, revision);
        let result = agent.call("undo", json!({"project": "breaks-once"}));
        assert_eq!(result["isError"], true);
        assert!(text(&result).contains("get_project before you repeat it"), "{result}");
        assert_eq!(engine.operations(), ["undo"]);
    }
}

#[test]
fn shows_pictures() {
    let engine = MadeUpEngine::with(&[]);
    let folder = engine.home.join("pictures");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("0 broken.png"), "no picture").unwrap();
    // Nothing is harder to pack than noise.
    let noise =
        |x: u32, y: u32| image::Rgb([x, y, x ^ y].map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8));
    RgbImage::from_fn(1568, 1000, noise).save(folder.join("1 large.png")).unwrap();
    for number in 2..8 {
        RgbImage::new(40, 30).save(folder.join(format!("{number} small.png"))).unwrap();
    }
    for revision in REVISIONS {
        let mut agent = agent(&engine.home, revision);
        let result = agent.call("look", json!({"project": "with-pictures"}));
        // Some clients would show the agent only this, and no picture.
        assert_eq!(result["structuredContent"], Value::Null);

        let content = result["content"].as_array().unwrap();
        let place = |name: &str| {
            let title = format!("{name}: {}", folder.join(format!("{name}.png")).display());
            content.iter().position(|block| block["text"] == title).unwrap()
        };
        assert_eq!(content.iter().filter(|block| block["type"] == "image").count(), 5);
        assert!(
            content[place("0 broken") + 1]["text"].as_str().unwrap().contains("can't be shown"),
            "{result}"
        );
        assert_eq!(content[place("6 small") + 1]["text"], content[place("7 small")]["text"]);

        let bytes = |block: &Value| BASE64_STANDARD.decode(block["data"].as_str().unwrap()).unwrap();
        let large = &content[place("1 large") + 1];
        assert_eq!(large["mimeType"], "image/jpeg");
        assert!(image::load_from_memory_with_format(&bytes(large), ImageFormat::Jpeg).is_ok());
        let small = &content[place("2 small") + 1];
        assert_eq!(small["mimeType"], "image/png");
        assert_eq!(bytes(small), fs::read(folder.join("2 small.png")).unwrap());
    }
}
