//! From the values of an operation, as its JSON Schema describes them, to the arguments of a command and back.

use clap::{
    Arg, ArgAction, ArgMatches,
    builder::{PossibleValue, PossibleValuesParser, TypedValueParser},
};
use serde_json::{Value, json};

use crate::names::{option, translate};

type Parsed = Result<Value, String>;

/// Arguments for the values of an operation. Those in `without_option` are given in this order, without an option.
///
/// The id of an argument tells where its value belongs, such as "height_mm" or "close_up.at".
pub fn arguments(schema: &Value, without_option: &[&str]) -> Vec<Arg> {
    let is_required =
        |name: &str| schema["required"].as_array().is_some_and(|all| all.contains(&name.into()));
    let mut arguments = Vec::new();
    for (name, property) in schema["properties"].as_object().into_iter().flatten() {
        let help = description(property);
        if let Some(parts) = property["properties"].as_object() {
            for (part, property) in parts {
                let others =
                    parts.keys().filter(|other| *other != part).map(|other| format!("{name}.{other}"));
                let help = format!("{help} {}", description(property));
                let arg = argument(format!("{name}.{part}"), property).help(help);
                arguments.push(arg.long(option(part)).requires_all(others));
            }
        } else {
            let arg = argument(name.clone(), property).help(help);
            arguments.push(match without_option.iter().position(|it| it == name) {
                Some(position) => arg.index(position + 1).required(is_required(name)),
                None => arg.long(option(name)),
            });
        }
    }
    arguments
}

/// The input of an operation from the arguments of its command.
pub fn input(matches: &ArgMatches) -> Value {
    let mut input = json!({});
    for id in matches.ids().map(|id| id.as_str()) {
        // Only the values of the operation are JSON, not the options of the command line itself.
        let Ok(Some(values)) = matches.try_get_many::<Value>(id) else { continue };
        let place = id.split('.').fold(&mut input, |place, key| &mut place[key]);
        for value in values {
            match (place.as_array_mut(), value.as_array()) {
                (Some(list), Some(more)) => list.extend_from_slice(more),
                _ => *place = value.clone(),
            }
        }
    }
    input
}

/// The description of a value.
pub fn description(described: &Value) -> String {
    on_command_line(described["description"].as_str().unwrap_or_default())
}

/// Puts a description from the source code into the words of the command line, where a path needn't be absolute.
pub fn on_command_line(description: &str) -> String {
    translate(description).replace("Absolute path", "Path")
}

fn argument(id: String, property: &Value) -> Arg {
    let unit = if id.ends_with("_mm") { "MM" } else { "NUMBER" };
    let arg = Arg::new(id.clone()).value_name(id.to_uppercase());
    match (type_of(property), type_of(&property["items"])) {
        ("boolean", _) if property["default"] == false => arg.action(ArgAction::SetTrue).value_parser(truth),
        ("boolean", _) => {
            arg.num_args(0..=1).default_missing_value("true").value_parser(truth).value_name("true|false")
        }
        ("integer", _) => arg.value_parser(whole_number).value_name(unit),
        ("number", _) => arg.value_parser(number).allow_hyphen_values(true).value_name(unit),
        ("array", "string") if id == "filaments" => {
            // Nothing between two commas is no name.
            let names = |text: &str| {
                Parsed::Ok(match text.trim() {
                    "" => json!([]),
                    name => json!([name]),
                })
            };
            arg.value_delimiter(',').value_parser(names).value_name("COLOUR,...")
        }
        ("array", "string") => {
            let files = |text: &str| path(text).map(|path| json!([path]));
            arg.num_args(1..).action(ArgAction::Append).value_parser(files).value_name("FILE")
        }
        ("array", _) if property["items"]["oneOf"].is_array() => {
            let names = choices(&property["items"]).map(|name| json!([name]));
            arg.action(ArgAction::Append).value_delimiter(',').value_parser(names)
        }
        ("array", items) => {
            let one = if items == "integer" { whole_number } else { number };
            let count = property["minItems"].as_u64();
            let list =
                arg.value_parser(move |text: &str| numbers(text, one, count)).allow_hyphen_values(true);
            list.value_name(match count {
                Some(2) => "X,Y",
                Some(3) => "X,Y,Z",
                _ => "NUMBER,...",
            })
        }
        // Paths look like any other text in the schema.
        ("string", _) if matches!(id.as_str(), "file" | "folder") => arg.value_parser(path),
        ("string", _) => arg.value_parser(|text: &str| Parsed::Ok(text.into())),
        // One of them is "-z".
        _ => arg.value_parser(choices(property)).allow_hyphen_values(true),
    }
}

fn type_of(property: &Value) -> &str {
    property["type"].as_str().unwrap_or_default()
}

/// One of several names, each with an explanation.
fn choices(property: &Value) -> impl TypedValueParser<Value = Value> + use<> {
    let choices = property["oneOf"].as_array().into_iter().flatten().map(|choice| {
        let name = choice["const"].as_str().unwrap_or_default();
        PossibleValue::new(name.to_owned()).help(description(choice))
    });
    PossibleValuesParser::new(choices).map(Value::from)
}

fn truth(text: &str) -> Parsed {
    text.parse::<bool>().map(Value::from).map_err(|_| "true or false is needed".into())
}

fn whole_number(text: &str) -> Parsed {
    text.parse::<u32>().map(Value::from).map_err(|_| "a whole number is needed".into())
}

fn number(text: &str) -> Parsed {
    let number = text.parse::<f64>().ok().filter(|number| number.is_finite());
    number.map(Value::from).ok_or_else(|| "a number such as 2.5 is needed".into())
}

/// Reads numbers with commas between them. The app writes places in brackets, so they may be copied like that.
fn numbers(text: &str, one: fn(&str) -> Parsed, count: Option<u64>) -> Parsed {
    let numbers = text.trim_matches(['[', ']']).split(',').map(|text| one(text.trim()));
    let numbers = numbers.collect::<Result<Vec<_>, _>>()?;
    match count {
        Some(count) if count != numbers.len() as u64 => Err(format!(
            "{count} numbers are needed, such as {}",
            if count == 2 { "12,-4" } else { "12,-4,30" }
        )),
        _ => Ok(numbers.into()),
    }
}

/// Makes a path absolute, because the engine works in another folder.
fn path(text: &str) -> Parsed {
    let path = std::path::absolute(text).map_err(|e| e.to_string())?.into_os_string().into_string();
    path.map(Value::from).map_err(|_| "the name of the folder you are in isn't readable text".into())
}
