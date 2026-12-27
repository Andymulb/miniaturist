//! What operations and their values are called on the command line.

/// The command for an operation, and which of its values it takes without an option.
pub fn command(operation: &str) -> (&str, &'static [&'static str]) {
    match operation {
        "list_projects" => ("list", &[]),
        "create_project" => ("new", &["name", "files"]),
        "get_project" => ("show", &[]),
        "add_files" => ("add", &["files"]),
        "cut_out" => ("cut-out", &["photo"]),
        "make_drafts" => ("drafts", &[]),
        "finish_draft" => ("finish", &["draft"]),
        "change_settings" => ("set", &[]),
        "compare_with_photos" => ("compare", &[]),
        "check_print" => ("check", &[]),
        "repair" => (operation, &["action"]),
        "set_base" => ("base", &[]),
        "set_colours" => ("colours", &[]),
        "undo" => (operation, &["steps"]),
        "delete_project" => ("delete", &[]),
        "wait" | "cancel" => (operation, &["work"]),
        _ => (operation, &[]),
    }
}

/// The option for a value: "height" for "height_mm".
pub fn option(value: &str) -> String {
    value.trim_end_matches("_mm").replace('_', "-")
}

/// Whether a value is only for programs that read the facts of an answer: the id of a figure, or of its colours.
pub fn is_for_programs(operation: &str, value: &str) -> bool {
    matches!((operation, value), ("repair" | "export", "figure") | ("export", "colours"))
}

/// Puts a text of the app into the words of the command line. "check_print" is "miniaturist check" there, and
/// `change_settings(turn=90)` is "miniaturist set --turn=90".
pub fn translate(text: &str) -> String {
    text.split_inclusive(char::is_whitespace).map(translate_word).collect()
}

fn translate_word(word: &str) -> String {
    let is_in_name = |c: char| c.is_alphanumeric() || c == '_';
    let (before, rest) = word.split_at(word.find(is_in_name).unwrap_or(word.len()));
    let (name, rest) = rest.split_at(rest.find(|c| !is_in_name(c)).unwrap_or(rest.len()));
    let (command, without_option) = command(name);
    let call = rest.strip_prefix('(').and_then(|rest| rest.split_once(')'));
    if let Some((given, after)) = call
        && let Some((of, value)) = given.split_once('=')
    {
        if value == "true" {
            return format!("{before}\"miniaturist {command} --{}\"{after}", option(of));
        }
        let option = if without_option.contains(&of) { String::new() } else { format!("--{}=", option(of)) };
        return format!("{before}\"miniaturist {command} {option}{}\"{after}", value.trim_matches('"'));
    }
    let value = rest.strip_prefix("=\"").and_then(|rest| rest.split_once('"'));
    if let Some((value, after)) = value.filter(|_| before.is_empty()) {
        return format!("--{}={value}{after}", option(name));
    }
    if rest.contains(is_in_name) {
        // Such as "cut_out.png".
        word.into()
    } else if command != name {
        format!("{before}\"miniaturist {command}\"{rest}")
    } else if name.ends_with("_mm") || matches!(name, "tip_lengthwise" | "tip_sideways" | "name_turn") {
        format!("{before}{}{rest}", option(name))
    } else {
        word.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_and_calls_are_translated() {
        for (text, translated) in [
            ("Call check_print again.\nOr look.", "Call \"miniaturist check\" again.\nOr look."),
            ("a cut-out (cut_out), so", "a cut-out (\"miniaturist cut-out\"), so"),
            ("This needs radius_mm, between 1 mm and 2 mm.", "This needs radius, between 1 mm and 2 mm."),
            ("cut_out.png, size_mm.stl: \"check_prints\"", "cut_out.png, size_mm.stl: \"check_prints\""),
            ("With change_settings(turn=-90), it", "With \"miniaturist set --turn=-90\", it"),
            ("Use change_settings(up=\"-y\").", "Use \"miniaturist set --up=-y\"."),
            ("make_drafts(more=true) makes 3.", "\"miniaturist drafts --more\" makes 3."),
            (
                "set_base(automatic=name), or name_turn.",
                "\"miniaturist base --automatic=name\", or name-turn.",
            ),
            ("Take figure=\"one\" with filaments.", "Take --figure=one with filaments."),
            ("repair(action=\"fix\") does all.", "\"miniaturist repair fix\" does all."),
        ] {
            assert_eq!(translate(text), translated);
        }
    }
}
