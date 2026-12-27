//! Everything the app can do, as one list. The command line, AI agents and the app in the browser call the same
//! operations, so their names and descriptions are written for people and agents alike.
//!
//! Lengths are millimetres on the figure at its present size, with the floor at z = 0, the head towards +X and the
//! viewer at -Y.

use std::path::PathBuf;

use miniaturist_figure::{BaseShape, Font, Method, Part, Up};
use schemars::{JsonSchema, Schema, generate::SchemaSettings, transform::RecursiveTransform};
use serde::Deserialize;
use serde_json::Value;

/// What an operation does to the person's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Changes nothing.
    Reads,
    /// Changes something.
    Changes,
}

/// An entry in the list of operations.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Name, for example `create_project`.
    pub name: &'static str,
    /// What it does and when to use it, in one line.
    pub description: String,
    /// What it does to the person's data.
    pub effect: Effect,
    /// JSON Schema of the values it takes.
    pub input: Value,
}

macro_rules! operations {
    ($( $(#[doc = $doc:literal])+ $name:literal $effect:ident $variant:ident; )+) => {
        /// An operation with its values.
        #[derive(Clone, Debug, PartialEq)]
        pub enum Operation {
            $( $(#[doc = $doc])+ $variant($variant), )+
        }

        impl Operation {
            /// All operations, in the order in which they are usually needed.
            pub fn list() -> Vec<Entry> {
                vec![ $( Entry {
                    name: $name,
                    description: in_one_line(concat!($($doc),+)),
                    effect: Effect::$effect,
                    input: schema::<$variant>(),
                }, )+ ]
            }

            /// Builds an operation from its name and values. The error says which value is wrong, and why.
            pub fn parse(name: &str, input: Value) -> Result<Self, String> {
                match name {
                    $( $name => serde_path_to_error::deserialize(input).map(Self::$variant).map_err(|e| e.to_string()), )+
                    _ => Err(format!("there is no operation called {name}")),
                }
            }

            /// Name of the operation.
            pub fn name(&self) -> &'static str {
                match self { $( Self::$variant(_) => $name, )+ }
            }
        }
    };
}

operations! {
    /// Lists all projects, the last used first, each with its state in one line.
    "list_projects" Reads ListProjects;

    /// Starts a project for one figure. Give it photos of the subject, which is cut out of them automatically: make_drafts
    /// turns one of them into a 3D model, and the others are compared with it. Or give it a 3D model that you have (PLY,
    /// STL, OBJ, GLB or 3MF). Returns the id of the project, which other operations ask for.
    "create_project" Changes CreateProject;

    /// Tells everything about a project. That is: files, settings, repairs, base, what was done last and by whom, and the
    /// answers to "Does it match the photo?" and "Can it be printed?" as far as they are known. Use it first when you
    /// come back to a project.
    "get_project" Reads GetProject;

    /// Adds photos or 3D models to a project. The newest model becomes the one in use.
    "add_files" Changes AddFiles;

    /// Corrects the cut-out of a photo. Pick which of the found subjects belong to the figure, or give a cut-out made
    /// elsewhere (PNG with transparency or in white on black, as large as the photo or with a longest side of 2048
    /// pixels). Returns a picture of the result.
    "cut_out" Changes CutOut;

    /// Makes 3 quick drafts of a 3D model from a photo with its cut-out, on this computer, and shows each from four sides.
    /// That takes minutes. Some drafts have a serious fault (14 of 81 in our trials): compare the pose with the photo,
    /// and count legs, ears and tails. Face and fur only come in the next step. Drafts that are there aren't made
    /// again. The first time, the app has to load its AI model (about 10 GB). When an agent asks for that, a person has
    /// to confirm it and the licence with a click first, unless they switched agents to full control.
    "make_drafts" Changes MakeDrafts;

    /// Makes the finished 3D model from a draft, puts it to use and makes the figure from it, on demand with its colours. That
    /// takes minutes. Then look at it, compare it with the photo and check the print.
    "finish_draft" Changes FinishDraft;

    /// Changes height, print method, the model in use and how the figure stands, or the name of the project. Values that
    /// are left out stay as they are.
    "change_settings" Changes ChangeSettings;

    /// Shows the figure in pictures. You see it from four sides, from the directions you name, or one place close up. Look
    /// before you judge form, face or lettering: the checks measure, but they don't see.
    "look" Reads Look;

    /// Answers "Does it match the photo?". Finds the camera's position, lays the photo over the figure and lists where the
    /// outlines clearly differ, in mm. One photo says nothing about depth, and a match doesn't prove a part right: other
    /// shapes can have the same outline. Judge by eye what no outline shows: details inside it, such as the face, and
    /// whether left and right are swapped.
    "compare_with_photos" Reads CompareWithPhotos;

    /// Answers "Can it be printed?" for the chosen print method. Fails if the figure falls over, if a foot hangs in the air
    /// or stands beside the base, if the name reaches over the edge or under the figure, or if a leg or the whole figure is
    /// too thin to come out whole. Everything else is a warning, such as other thin parts or a hollow space
    /// inside. The limits are rules of thumb for each method, not measurements; a leg counts as thick as a round one with
    /// the same cross-section. Names every problem with an id, a place in mm and, where possible, a repair that helps,
    /// and marks them all in a picture. Other operations only count the warnings.
    "check_print" Reads CheckPrint;

    /// Repairs the figure. "fix" alone carries out everything that check_print suggests. Or work on one place: remove a thin
    /// part, thicken, smooth, close a hole, or cut the underside flat. Name the problem from check_print by its id, or a
    /// place in mm. Returns pictures from before and after, and the new print check. The ids of the problems are new, too.
    "repair" Changes RepairFigure;

    /// Sets the base, the raised name on it and how deep the figure stands in it. Size and place of both are automatic until
    /// you set them, and "automatic" brings that back. Values that are left out stay as they are. Returns pictures; read
    /// the name on them letter by letter.
    "set_base" Changes SetBase;

    /// Sets the colours of the figure, its base and its name. A base or name in a colour of its own costs a few minutes of
    /// printing, because the printer has to change the filament now and then; several filaments in the figure cost many hours.
    /// "photo" takes the colours from the photo that the 3D model was made from. That takes minutes, and the first time the app
    /// has to load 3.5 GB, which a person confirms with a click. Soft fur becomes patchy with few filaments; `full`
    /// prints all colours, at a print service. `at` corrects a place. The app matches the colours to the side that the photo
    /// shows, if it finds that side. Those on the other sides are a guess, and no shade is exact: say so. Values that are left
    /// out stay as they are. Returns pictures from four sides. Look at eyes, nose, paws and the back.
    "set_colours" Changes SetColours;

    /// Takes back the last changes of a project, or brings them back with redo. Or makes everything as it was after an
    /// earlier change.
    "undo" Changes Undo;

    /// Writes the files for printing. These are 3MF and STL, with a picture for approval; the 3MF opens in the slicer if
    /// you want. For a figure in several colours and a print service, it is a ZIP in place of the 3MF. When an agent asks
    /// for it, a person has to confirm with a click first, unless they switched agents to full control. A figure that failed
    /// its print check can still be exported; its files are then marked "not passed".
    "export" Changes Export;

    /// Deletes a project with all its files for good. When an agent asks for it, a person has to confirm with a click
    /// first, unless they switched agents to full control.
    "delete_project" Changes DeleteProject;

    /// Waits for unfinished work, or for a person's click. Answers after 45 seconds at the latest; call it again if the
    /// work isn't finished by then.
    "wait" Reads Wait;

    /// Stops unfinished work, or takes back a request for a person's click.
    "cancel" Changes Cancel;
}

/// The schema of an operation's values, as simple as many AI services need it: one type for each value, no references.
fn schema<T: JsonSchema>() -> Value {
    let mut settings = SchemaSettings::draft2020_12().with_transform(RecursiveTransform(simplify));
    settings.meta_schema = None;
    settings.inline_subschemas = true;
    let mut schema = settings.into_generator().into_root_schema_for::<T>();
    // The operation has both.
    schema.remove("title");
    schema.remove("description");
    schema.to_value()
}

fn simplify(schema: &mut Schema) {
    // "A number or null": a value that isn't needed can be left out.
    if let Some(Value::Array(mut choices)) = schema.remove("anyOf")
        && let Value::Object(first) = choices.swap_remove(0)
    {
        first.into_iter().for_each(|(key, value)| _ = schema.ensure_object().entry(key).or_insert(value));
    }
    if let Some(kind) = schema.get("type").and_then(|kind| kind.get(0)).cloned() {
        schema.insert("type".into(), kind);
    }
    schema.remove("format");
    if let Some(Value::String(description)) = schema.get_mut("description") {
        *description = in_one_line(description);
    }
}

/// Takes out the line breaks of the source code.
fn in_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lists all projects.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListProjects {}

/// Starts a project.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProject {
    /// Name of the project, for example "Luna".
    pub name: String,
    /// Absolute paths of photos and 3D models on this computer.
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Height of the figure without its base, in mm. 70 if left out.
    pub height_mm: Option<f32>,
    /// How it will be printed. "filament-0.4" if left out: a home printer with a 0.4 mm nozzle.
    pub method: Option<Method>,
}

/// Tells everything about a project.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetProject {
    /// Id of the project.
    pub project: String,
}

/// Adds files to a project.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddFiles {
    /// Id of the project.
    pub project: String,
    /// Absolute paths of photos and 3D models on this computer.
    pub files: Vec<PathBuf>,
}

/// Corrects the cut-out of a photo.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CutOut {
    /// Id of the project.
    pub project: String,
    /// Id of the photo, for example "photo-1".
    pub photo: String,
    /// Numbers of the subjects that belong to the figure, as listed by get_project. Just 0 takes a photo that shows
    /// something else out of the project.
    #[serde(default)]
    pub subjects: Vec<u32>,
    /// Absolute path of a cut-out made elsewhere.
    pub file: Option<PathBuf>,
}

/// Makes drafts of a 3D model.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MakeDrafts {
    /// Id of the project.
    pub project: String,
    /// Id of the photo to make them from. Only needed if there are several with a cut-out: name the one that shows all of
    /// the subject best.
    pub photo: Option<String>,
    /// Makes 3 more, if none of those that are there fits.
    #[serde(default)]
    pub more: bool,
}

/// Makes the finished 3D model from a draft.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinishDraft {
    /// Id of the project.
    pub project: String,
    /// Id of the draft. Its number is enough as long as only one photo has a draft with it.
    pub draft: String,
    /// Makes the colours from the photo right after it, like set_colours with figure "photo". That takes 1 to 3 minutes
    /// longer, and the first time, the app has to load 3.5 GB more.
    #[serde(default)]
    pub colours: bool,
}

/// Changes the settings of a figure.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeSettings {
    /// Id of the project.
    pub project: String,
    /// New name of the project. Its id stays, and undo doesn't bring the old name back.
    pub name: Option<String>,
    /// Id of the model to use, for example "model-1".
    pub model: Option<String>,
    /// Height of the figure without its base, in mm.
    pub height_mm: Option<f32>,
    /// How it will be printed.
    pub method: Option<Method>,
    /// Turns the figure on its base, in degrees counter-clockwise seen from above. At 0 its higher end, usually the head,
    /// points to the viewer's right, at -90 towards the viewer.
    pub turn: Option<f32>,
    /// Side of the raw model that has to be up, for a figure that stands on its head or lies on its side. Look at the raw
    /// model to find it: from that side, you see the figure from above.
    pub up: Option<Up>,
    /// True sets the figure on its feet: the app tips it and makes legs a few mm longer or shorter where they need it. That
    /// is how it starts, and this also takes back what was tipped by hand. False keeps the tilt of the raw model.
    pub level: Option<bool>,
    /// Tips the figure by hand, on top of how the app sets it, in degrees from -45 to 45. Positive lowers the end that points
    /// right at turn 0, usually the head. Feet that hang in the air afterwards are told.
    pub tip_lengthwise: Option<f32>,
    /// The same to the side. Positive lowers the side that faces the viewer at turn 0.
    pub tip_sideways: Option<f32>,
}

/// Shows the figure in pictures.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// Id of the project.
    pub project: String,
    /// Directions to look from, in degrees around the figure: 0 is the viewer's side, 90 the one on its right, 180 the
    /// back. If left out, four sides from which legs, ears and tails hide each other as little as possible.
    #[serde(default)]
    pub from: Vec<f32>,
    /// Looks closer at one place.
    pub close_up: Option<Place>,
    /// Shows the whole raw model in its own colours instead of the finished figure.
    #[serde(default)]
    pub raw_model: bool,
}

/// A place on the figure with its surroundings.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// Position [x, y, z] in mm: x to the viewer's right, y away from the viewer, z up from the floor.
    pub at: [f32; 3],
    /// Reach around it in mm.
    pub radius_mm: f32,
}

/// Compares the figure with the photos.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompareWithPhotos {
    /// Id of the project.
    pub project: String,
}

/// Checks whether the figure can be printed.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckPrint {
    /// Id of the project.
    pub project: String,
}

/// Repairs the figure.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepairFigure {
    /// Id of the project.
    pub project: String,
    /// What to do.
    pub action: RepairAction,
    /// Id of a problem from check_print: the repair works at its place. If left out, "fix" carries out every repair that
    /// check_print suggests.
    pub problem: Option<String>,
    /// Position [x, y, z] in mm, if no problem is named: x to the viewer's right, y away from the viewer, z up from the
    /// floor.
    pub at: Option<[f32; 3]>,
    /// Reach around the position in mm. For "thicken", "smooth" and "close-hole".
    pub radius_mm: Option<f32>,
    /// For "thicken": material to add on each side, in mm, on top of what was added there before. For "cut-flat": height
    /// of the cut above the lowest point of the figure, in mm.
    pub amount_mm: Option<f32>,
    /// For "smooth": from 0 (nothing) to 1 (strong). 0.5 if left out.
    pub strength: Option<f32>,
    /// Id of the figure that this was chosen on, for programs. If the figure has changed since, nothing is done.
    pub figure: Option<String>,
}

/// What a repair does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RepairAction {
    /// Carries out what check_print suggests, for one problem or for all. That can also set the figure back on its feet or
    /// make base and name fit again.
    Fix,
    /// Takes off the thin part at a place, such as a strap or a splinter, and what hangs on it alone. Name the place where
    /// it leaves the body. Look first: ears, tails and legs are thin too.
    Remove,
    /// Adds material around a place, fading out towards the rim.
    Thicken,
    /// Smooths a rough place, fading out towards the rim.
    Smooth,
    /// Closes a hole or a gap that is narrower than the reach. A wide dent stays.
    CloseHole,
    /// Cuts the underside flat, for ragged bottoms.
    CutFlat,
}

/// Sets the base, the name on it and how deep the figure stands in it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetBase {
    /// Id of the project.
    pub project: String,
    /// Outline of the base.
    pub shape: Option<BaseShape>,
    /// Parts that the app sets by itself again: "stand" for how the figure is tipped and how deep it stands, "base" for size,
    /// place and thickness of the base, "name" for size, direction, place and relief of the name. Other values in the same
    /// call count on top of that.
    #[serde(default)]
    pub automatic: Vec<Part>,
    /// Name in raised letters, wide enough for the print method in every typeface. By itself it stands in front, or on the
    /// right if that side of the base is clearly longer. An empty text takes it off.
    pub name: Option<String>,
    /// Typeface of the name.
    pub font: Option<Font>,
    /// Thickness of the base in mm. 4 at first.
    pub height_mm: Option<f32>,
    /// Length of the base from the viewer's left to right in mm, from 10 to 500. For a round base its diameter. If nobody has
    /// set it, the base is as large as the feet and the name need.
    pub length_mm: Option<f32>,
    /// Width of the base from front to back in mm, from 10 to 500. A round base ignores it.
    pub width_mm: Option<f32>,
    /// How far the base lies [to the right, to the back] of its place under the feet, in mm.
    pub move_mm: Option<[f32; 2]>,
    /// Distance between the feet and the rim in mm, for sizes that nobody has set. 5 at first. An oval comes closer to feet at
    /// the corners.
    pub margin_mm: Option<f32>,
    /// How deep the figure stands in the base, in mm. 1 at first. More hides a ragged underside.
    pub sink_mm: Option<f32>,
    /// Height of a capital letter in mm, up to 100. The smallest that can be printed depends on typeface and print method;
    /// get_project tells it. The base grows with the letters if nobody has set its size, and so it does for a long name.
    pub letter_mm: Option<f32>,
    /// Length of the whole name in mm, instead of the height of its letters.
    pub name_length_mm: Option<f32>,
    /// From where the name is read, in degrees: 0 from the front, 90 from the right, 180 from the back, -90 from the left.
    /// Without name_at_mm, the name goes to the nearest of the four edges by itself. That fits 0, 90, 180 and -90; any other
    /// direction needs a place with name_at_mm as well.
    pub name_turn: Option<f32>,
    /// Middle of the name, [to the right, to the back] of the middle of the base, in mm. What reaches over the edge is cut off.
    pub name_at_mm: Option<[f32; 2]>,
    /// How far the letters stand out in mm, from 0.4 to 3. 0.8 if nobody has set it, 1 for a print service.
    pub relief_mm: Option<f32>,
}

/// Sets the colours of the figure, its base and its name.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetColours {
    /// Id of the project.
    pub project: String,
    /// "photo" gives the figure the colours of the photo that its 3D model was made from, and makes them if they aren't there
    /// yet. "model" takes those of a 3D model from a file, if it has any. "one" goes back to a single colour.
    pub figure: Option<FigureColours>,
    /// How a figure in the colours of its photo or 3D model is printed. True: in full colour, by a print service; thin parts
    /// need more material there, and nothing is ordered. False: in a few filaments. That sets the print method as well: false
    /// takes the filament printer that was chosen before, and with figure="one", the method from before full colour. If left
    /// out, the method stays as it is.
    pub full: Option<bool>,
    /// Makes new colours from the photo for the same shape, if those that are there don't fit.
    #[serde(default)]
    pub other_try: bool,
    /// The filaments for the figure: white, ivory, beige, light grey, grey, black, brown, dark brown, orange, red, yellow,
    /// green, light blue, blue, purple, pink or #rrggbb. A figure in the colours of its photo or 3D model gets 1 to 4 of them,
    /// and an empty list lets the app choose up to 3. A figure in one colour gets one, and an empty list leaves it open. The
    /// whole print has at most 4 colours, base and name included.
    pub filaments: Option<Vec<String>>,
    /// The colour of the base, or "automatic": like the figure, the lightest of its filaments, or a light grey if it has all its
    /// colours.
    pub base: Option<String>,
    /// The same for the name on the base: like the figure, the darkest of its filaments, or nearly black.
    pub name: Option<String>,
    /// Corrects one place on a figure in the colours of its photo or 3D model: its position [x, y, z] in mm, as in the
    /// pictures. Together with `colour`, and without any other choice.
    pub at: Option<[f32; 3]>,
    /// Makes that a round dot, so many mm across, from 1 to 30: 1.5 for an eye. If left out, the whole marking that lies there
    /// gets the colour, such as a mane or a white foot. A print service only prints dots.
    pub size_mm: Option<f32>,
    /// The colour of that place, by its name or as #rrggbb.
    pub colour: Option<String>,
    /// Makes a figure in all its colours darker or brighter, from 0.7 to 3 times the light. 1 leaves it as it is: the app has
    /// already matched colours from the photo to the side that the photo shows. Another value helps if the photo itself is too
    /// dark or too bright.
    pub brightness: Option<f32>,
}

/// Where the colours of a figure come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FigureColours {
    /// One filament.
    One,
    /// The photo that the 3D model was made from.
    Photo,
    /// The 3D model.
    Model,
}

/// Takes back changes, or brings them back.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    /// Id of the project.
    pub project: String,
    /// Number of changes. 1 if left out.
    pub steps: Option<u32>,
    /// Brings back changes that were undone.
    #[serde(default)]
    pub redo: bool,
    /// Id of the change that has to go first, as listed by get_project. If it isn't the next one any more, nothing is done.
    pub change: Option<String>,
    /// Id of an earlier change, as listed by get_project, for making everything as it was after it. This is a new change
    /// that can be undone, too. Takes no other values.
    pub back_to: Option<String>,
}

/// Writes the files for printing.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Export {
    /// Id of the project.
    pub project: String,
    /// Absolute path of the folder for the files. The project's own "export" folder if left out.
    pub folder: Option<PathBuf>,
    /// Opens the 3MF in the installed slicer afterwards.
    #[serde(default)]
    pub open_in_slicer: bool,
    /// Language of the words in the picture for approval.
    #[serde(default)]
    pub language: Language,
    /// Id of the figure that is meant, for programs. If the figure has changed since, nothing is done.
    pub figure: Option<String>,
    /// Id of its colours that are meant, for programs. If they have changed since, nothing is done.
    pub colours: Option<String>,
}

/// The languages of the app in the browser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// English.
    #[default]
    En,
    /// German.
    De,
}

/// Deletes a project for good.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteProject {
    /// Id of the project.
    pub project: String,
}

/// Waits for running work or a person's click.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    /// Id of the work, as given by the operation that started it.
    pub work: String,
}

/// Stops running work.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cancel {
    /// Id of the work, as given by the operation that started it.
    pub work: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn every_entry_explains_itself() {
        let list = Operation::list();
        assert_eq!(list.len(), 19);
        for entry in &list {
            assert!(entry.description.len() > 40, "{}", entry.name);
            // Some AI services refuse tools whose values offer a choice at the top level.
            assert_eq!(entry.input["type"], "object", "{}", entry.name);
            assert!(entry.input.get("oneOf").is_none(), "{}", entry.name);
            let text = entry.input.to_string() + &entry.description;
            assert!(!["$ref", "anyOf", "null", "\n"].iter().any(|word| text.contains(word)), "{text}");
        }
    }

    #[test]
    fn reads_values_and_explains_mistakes() {
        let repair = Operation::parse(
            "repair",
            json!({"project": "luna", "action": "thicken", "at": [1, 2, 3], "radius_mm": 4, "amount_mm": 0.5}),
        );
        assert!(matches!(
            repair,
            Ok(Operation::RepairFigure(RepairFigure { action: RepairAction::Thicken, .. }))
        ));
        let error = Operation::parse("set_base", json!({"project": "luna", "shape": "star"})).unwrap_err();
        assert!(error.contains("star") && error.contains("oval"), "{error}");
        let error = Operation::parse("get_project", json!({"projekt": "luna"})).unwrap_err();
        assert!(error.contains("projekt") && error.contains("project"), "{error}");
        assert!(Operation::parse("print", json!({})).is_err());
    }
}
