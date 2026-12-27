//! The types of the engine for the browser, written from the same schemas as the values that agents and the command line
//! give. So both sides can't drift apart.

use std::path::Path;

use miniaturist_colours::ColourName;
use schemars::{SchemaGenerator, generate::SchemaSettings};

use super::*;
use crate::{
    drafts::Drafts,
    facts::{Answers, Exported, ProjectFacts, ProjectList, RawModel},
    now::Now,
    refused::Refusal,
    what_if::WhatIf,
    words::word,
    work::Unfinished,
};

const HEAD: &str = "\
// Written by a test of the engine from its Rust types (crates/engine/src/tests/types.rs). Don't change it here: change the
// types there, then run `cargo test`.
//
// Lengths are mm on the finished figure, places are [x, y, z]: x to the viewer's right, y away from the viewer, z up from
// the floor. Times are texts like \"2027-01-03T14:05:09.123Z\". \"None\" in a comment is null here.
";

/// The type of `data` in the answer to an operation.
fn facts(operation: &str) -> &'static str {
    match operation {
        "list_projects" => "ProjectList",
        "get_project" => "ProjectFacts",
        "make_drafts" => "Drafts",
        "export" => "Exported",
        "look" => "Answers | RawModel",
        "delete_project" => "{ deleted: string }",
        "cancel" => "{ stopped: boolean }",
        // The same as the operation that it waits for.
        "wait" => "unknown",
        _ => "Answers",
    }
}

/// All types that the engine sends.
fn generator() -> SchemaGenerator {
    let mut generator = SchemaSettings::draft2020_12().for_serialize().into_generator();
    generator.subschema_for::<Now>();
    generator.subschema_for::<Answer>();
    generator.subschema_for::<Refusal>();
    generator.subschema_for::<Answers>();
    generator.subschema_for::<ProjectFacts>();
    generator.subschema_for::<ProjectList>();
    generator.subschema_for::<Drafts>();
    generator.subschema_for::<Exported>();
    generator.subschema_for::<RawModel>();
    generator.subschema_for::<Unfinished>();
    generator.subschema_for::<WhatIf>();
    generator
}

fn types() -> String {
    let mut text = HEAD.to_owned();
    for (name, schema) in generator().definitions() {
        let is_object = schema["properties"].is_object() && union(schema).is_none();
        let (head, comment) = (if is_object { "interface" } else { "type" }, comment(schema, 0));
        let body = type_of(schema, 0);
        let is = if is_object {
            " "
        } else if body.starts_with('\n') {
            " ="
        } else {
            " = "
        };
        text += &format!("\n{comment}export {head} {name}{is}{body}\n");
    }
    let mut inputs = String::new();
    let mut outputs = String::new();
    for entry in Operation::list() {
        let name = entry.name;
        inputs += &format!("  /** {} */\n  {name}: {}\n", entry.description, type_of(&entry.input, 1));
        outputs += &format!("  {name}: {}\n", facts(name));
    }
    text += "\n/** The usual colours of filament, in the order in which people see them. */\n";
    text += "export const USUAL_COLOURS: Record<ColourName, Colour> = {\n";
    text.extend(ColourName::ALL.map(|name| format!("  {}: \"{}\",\n", word(name), name.colour())));
    text += "}\n";
    text += &format!(
        "\n/** The values that each operation takes. */\nexport interface Operations {{\n{inputs}}}\n"
    );
    text +=
        "\n/** What `data` holds if an operation failed: why, and the project if the work got so far. */\n";
    text += "export type Failure = Refusal & { project?: string }\n";
    text += "\n/** What `data` holds in the answer to each operation, unless that failed or is `Unfinished`. */\n";
    text + &format!("export interface Facts {{\n{outputs}}}\n")
}

fn comment(schema: &Value, depth: usize) -> String {
    let text = schema["description"].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>();
    if text.is_empty() { String::new() } else { format!("{}/** {} */\n", indent(depth), text.join(" ")) }
}

fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

fn union(schema: &Value) -> Option<&Vec<Value>> {
    schema["oneOf"].as_array().or(schema["anyOf"].as_array())
}

/// A schema in TypeScript. Its first line stands behind something, the others `depth` steps to the right.
fn type_of(schema: &Value, depth: usize) -> String {
    let object = schema["properties"].is_object().then(|| object(schema, depth));
    let choice = union(schema).map(|choices| {
        let is_told = choices.iter().any(|choice| choice["description"].is_string() && depth == 0);
        if is_told && object.is_none() {
            let line = |choice| {
                let inner = type_of(choice, depth + 1);
                format!("\n{}{}| {inner}", comment(choice, depth + 1), indent(depth + 1))
            };
            return choices.iter().map(line).collect::<String>();
        }
        choices.iter().map(|choice| type_of(choice, depth)).collect::<Vec<_>>().join(" | ")
    });
    match (object, choice) {
        (Some(object), Some(choice)) => return format!("{object} & ({choice})"),
        (Some(one), None) | (None, Some(one)) => return one,
        (None, None) => {}
    }
    if let Some(path) = schema["$ref"].as_str() {
        return path.rsplit('/').next().unwrap().into();
    }
    if !schema["const"].is_null() {
        return schema["const"].to_string();
    }
    if let Some(values) = schema["enum"].as_array() {
        return values.iter().map(Value::to_string).collect::<Vec<_>>().join(" | ");
    }
    let kinds = match &schema["type"] {
        Value::Array(kinds) => kinds.clone(),
        Value::Null => return "unknown".into(),
        kind => vec![kind.clone()],
    };
    let kinds = kinds.iter().map(|kind| match kind.as_str().unwrap() {
        "integer" | "number" => "number".into(),
        "array" => {
            let item = type_of(&schema["items"], depth);
            match (schema["minItems"].as_u64(), schema["maxItems"].as_u64()) {
                (Some(count), Some(most)) if count == most && count < 5 => {
                    format!("[{}]", vec![item; count as usize].join(", "))
                }
                _ if item.contains(' ') => format!("({item})[]"),
                _ => format!("{item}[]"),
            }
        }
        "object" => "Record<string, never>".into(),
        other => other.to_owned(),
    });
    kinds.collect::<Vec<String>>().join(" | ")
}

fn object(schema: &Value, depth: usize) -> String {
    let required = schema["required"].as_array().cloned().unwrap_or_default();
    let properties = schema["properties"].as_object().unwrap();
    let is_told = depth < 2 && properties.values().any(|property| property["description"].is_string());
    let fields: Vec<_> = properties
        .iter()
        .map(|(name, property)| {
            let mark = if required.contains(&name.as_str().into()) { "" } else { "?" };
            let field = format!("{name}{mark}: {}", type_of(property, depth + 1));
            if is_told { comment(property, depth + 1) + &indent(depth + 1) + &field } else { field }
        })
        .collect();
    match fields.join("; ") {
        _ if is_told || depth == 0 => {
            let separator = if is_told { String::new() } else { indent(depth + 1) };
            let fields: String = fields.iter().map(|field| format!("{separator}{field}\n")).collect();
            format!("{{\n{fields}{}}}", indent(depth))
        }
        fields if fields.is_empty() => "Record<string, never>".into(),
        fields => format!("{{ {fields} }}"),
    }
}

#[test]
fn the_browser_knows_the_same_types() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/engine.ts");
    let types = types();
    if fs::read_to_string(&file).is_ok_and(|old| old == types) {
        return;
    }
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, types).unwrap();
    panic!("web/src/engine.ts was out of date. It has just been written anew, so commit it with your change");
}

/// The table above is written by hand.
#[test]
fn each_operation_answers_with_its_facts() {
    let lab = Lab::new();
    let id = lab.project();
    let generator = generator();
    let check = |name: &str, answer: &Answer, facts: &str| {
        let (data, schema) = (&answer.data, &generator.definitions()[facts]);
        let is_known = |field: &String| schema["properties"].get(field).is_some();
        assert!(data.as_object().unwrap().keys().all(is_known), "{name}: {data}");
        let required = schema["required"].as_array().unwrap();
        assert!(required.iter().all(|field| data.get(field.as_str().unwrap()).is_some()), "{name}: {data}");
    };
    for (name, input) in [
        ("list_projects", json!({})),
        ("create_project", json!({"name": "Bello"})),
        ("get_project", json!({"project": id})),
        ("add_files", json!({"project": id, "files": [lab.cut_out()]})),
        ("cut_out", json!({"project": id, "photo": "photo-1", "file": lab.cut_out()})),
        ("change_settings", json!({"project": id, "turn": 20})),
        ("look", json!({"project": id})),
        ("compare_with_photos", json!({"project": id})),
        ("check_print", json!({"project": id})),
        ("repair", json!({"project": id, "action": "fix"})),
        ("set_base", json!({"project": id, "name": "Luna"})),
        ("set_colours", json!({"project": id, "name": "black"})),
        ("undo", json!({"project": id})),
        ("export", json!({"project": id})),
    ] {
        check(name, &lab.succeed(name, input), facts(name).split(" | ").next().unwrap());
    }
    check("look", &lab.succeed("look", json!({"project": id, "raw_model": true})), "RawModel");
    lab.workshop.is_slow.store(true, SeqCst);
    let input = json!({"project": id, "height_mm": 80});
    let work = lab.begin("change_settings", input, 80.0);
    let codex = Caller::agent("Codex");
    check("wait", &lab.run_for(&codex, "wait", json!({"work": work}), Duration::ZERO), "Unfinished");
    lab.succeed("cancel", json!({"work": work}));
}
