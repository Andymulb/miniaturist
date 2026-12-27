use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    io::{BufReader, Cursor, Read},
    mem,
    str::FromStr,
};

use glam::{Affine3A, Vec3};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use zip::ZipArchive;

use super::{MAIN_PART, RELATIONS};
use crate::{
    Mesh,
    files::{Fault, MOST_TRIANGLES, check, text, without_unused_points},
};

/// Where Bambu Studio and OrcaSlicer say what each component is for.
const SETTINGS: &str = "Metadata/model_settings.config";

/// Most objects, with every use of an object counted.
const MOST_OBJECTS: usize = 10_000;
/// Most bytes of a tag or a text.
const LONGEST_TAG: u64 = 1_000_000;
/// Most tags inside each other. A model needs six.
const DEEPEST: usize = 100;

pub const MISSING: &str = "it refers to an object that isn't there";
pub const TOO_MANY: &str = "it has too many objects, or some that contain themselves";

struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    /// How many bytes of XML the archive may still unpack to.
    left: u64,
    /// Objects and uses of objects so far.
    objects: usize,
}

struct Part {
    /// Length of its unit in mm.
    unit: f32,
    objects: Vec<Object>,
    /// What to build. Only counts in the main part.
    items: Vec<Placement>,
}

/// Has either triangles or components.
struct Object {
    id: u32,
    /// False for supports and other things that help to print.
    is_model: bool,
    mesh: Mesh,
    components: Vec<Placement>,
}

/// Components that only change how others are printed, such as support blockers: the number of the object they are in,
/// their position in it, and the number of the object they use.
type Modifiers = HashSet<(u32, usize, u32)>;

/// One use of an object.
struct Placement {
    /// Name of the part that has the object, if it's another one.
    part: Option<String>,
    object: u32,
    place: Affine3A,
}

pub fn read(bytes: &[u8]) -> Result<Mesh, Fault> {
    let archive = ZipArchive::new(Cursor::new(bytes));
    let archive = archive.map_err(|error| format!("its archive is damaged or incomplete: {error}"))?;
    // Real models have about 85 bytes of XML per triangle and shrink to a fifth of that. An archive that goes far beyond
    // is made to fill the memory.
    let left = (100 * bytes.len() as u64 + LONGEST_TAG).min(100 * MOST_TRIANGLES as u64);
    let mut package = Package { archive, left, objects: 0 };

    let main = package.main_part()?;
    let mut parts = HashMap::new();
    let mut names = vec![main.clone()];
    while let Some(name) = names.pop() {
        if parts.contains_key(&name) {
            continue;
        }
        let part = package.part(&name)?;
        let components = part.objects.iter().flat_map(|object| &object.components);
        names.extend(part.items.iter().chain(components).filter_map(|placement| placement.part.clone()));
        parts.insert(name, part);
    }
    build(&parts[&main], &parts, &package.modifiers()?)
}

/// Puts everything the main part lists in its place, except for modifiers.
fn build(main: &Part, parts: &HashMap<String, Part>, modifiers: &Modifiers) -> Result<Mesh, Fault> {
    let mut uses: Vec<_> = main.items.iter().map(|item| (main, item, Affine3A::IDENTITY)).collect();
    let mut meshes = Vec::new();
    // The list grows on the way, because objects can hold other objects.
    let mut next = 0;
    while let Some(&(part, placement, above)) = uses.get(next) {
        let part = placement.part.as_ref().map_or(part, |name| &parts[name]);
        let object = part.objects.binary_search_by_key(&placement.object, |object| object.id);
        let object = &part.objects[object.map_err(|_| MISSING)?];
        let place = above * placement.place;
        if object.is_model {
            meshes.push((&object.mesh, place));
        }
        for (i, component) in object.components.iter().enumerate() {
            if !modifiers.contains(&(object.id, i, component.object)) {
                uses.push((part, component, place));
            }
        }
        if uses.len() > MOST_OBJECTS {
            return Err(TOO_MANY.into());
        }
        next += 1;
    }
    // Any number of uses can share a mesh, so count before copying.
    let found = meshes.iter().map(|(mesh, _)| mesh.triangles.len()).sum();
    if found > MOST_TRIANGLES {
        return Err(Fault::TooLarge(found));
    }
    let mut all = Mesh::default();
    for (mesh, place) in meshes {
        let mut mesh = mesh.clone();
        mesh.transform(place);
        all.append(&mesh);
    }
    Ok(all)
}

impl Package<'_> {
    fn main_part(&mut self) -> Result<String, Fault> {
        let mut name = None;
        self.tags(RELATIONS, |tag| {
            if tag.name().0 == "Relationship" && attribute(tag, "Type").as_deref() == Some(MAIN_PART) {
                name = part_name(tag, "Target");
            }
            Ok(())
        })?;
        Ok(name.ok_or("it doesn't say where its model is")?)
    }

    fn part(&mut self, name: &str) -> Result<Part, Fault> {
        let mut part = Part { unit: 1.0, objects: Vec::new(), items: Vec::new() };
        let mut objects = self.objects;
        self.tags(name, |tag| {
            objects += usize::from(matches!(tag.name().0, "object" | "component" | "item"));
            if objects > MOST_OBJECTS {
                return Err(TOO_MANY.into());
            }
            part.add(tag).ok_or_else(|| text::bad_line(tag.as_bytes()))
        })?;
        self.objects = objects;
        for object in &mut part.objects {
            object.mesh = without_unused_points(check(mem::take(&mut object.mesh))?);
        }
        part.objects.sort_by_key(|object| object.id);
        Ok(part)
    }

    fn modifiers(&mut self) -> Result<Modifiers, Fault> {
        let mut modifiers = Modifiers::new();
        if self.archive.index_for_name(SETTINGS).is_none() {
            return Ok(modifiers);
        }
        let (mut object, mut position) = (None, 0);
        self.tags(SETTINGS, |tag| {
            match tag.name().0 {
                "object" => (object, position) = (number(tag, "id"), 0),
                "part" => {
                    let is_model = attribute(tag, "subtype").is_none_or(|purpose| purpose == "normal_part");
                    if let (Some(object), Some(part), false) = (object, number(tag, "id"), is_model) {
                        modifiers.insert((object, position, part));
                    }
                    position += 1;
                }
                _ => {}
            }
            Ok(())
        })?;
        Ok(modifiers)
    }

    /// Shows every opening tag of a file in the archive.
    fn tags(
        &mut self,
        name: &str,
        mut show: impl FnMut(&BytesStart) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        let file =
            self.archive.by_name(name).map_err(|error| format!("{name} in it can't be read: {error}"))?;
        let mut xml = Reader::from_reader(BufReader::with_capacity(1 << 16, file).take(0));
        let mut buffer = Vec::new();
        let mut depth = 0;
        loop {
            buffer.clear();
            let left = self.left.saturating_sub(xml.buffer_position());
            xml.get_mut().set_limit(left.min(LONGEST_TAG));
            let event = xml.read_event_into(&mut buffer);
            if xml.get_ref().limit() == 0 {
                return Err("it unpacks to far more than a model needs".into());
            }
            match event.map_err(|error| format!("{name} in it is damaged: {error}"))? {
                Event::Start(tag) => {
                    depth += 1;
                    show(&tag)?;
                }
                Event::Empty(tag) => show(&tag)?,
                Event::End(_) => depth -= 1,
                Event::DocType(_) => {
                    return Err(format!("{name} in it has a DOCTYPE, which 3MF forbids").into());
                }
                Event::Eof if depth == 0 => break,
                Event::Eof => return Err(format!("{name} in it ends early").into()),
                _ => {}
            }
            if depth > DEEPEST {
                return Err(format!("{name} in it has more than {DEEPEST} tags inside each other").into());
            }
        }
        self.left = self.left.saturating_sub(xml.buffer_position());
        Ok(())
    }
}

impl Part {
    /// Takes in an opening tag. Those of extensions have a prefix and don't matter.
    fn add(&mut self, tag: &BytesStart) -> Option<()> {
        match (tag.name().0, self.objects.last_mut()) {
            ("model", _) => self.unit = unit(attribute(tag, "unit").as_deref())?,
            ("object", _) => self.objects.push(Object {
                id: number(tag, "id")?,
                is_model: !matches!(
                    attribute(tag, "type").as_deref(),
                    Some("support" | "solidsupport" | "other")
                ),
                mesh: Mesh::default(),
                components: Vec::new(),
            }),
            ("vertex", Some(object)) => {
                let point: [f32; 3] = triple(tag, ["x", "y", "z"])?;
                object.mesh.positions.push(Vec3::from(point) * self.unit);
            }
            ("triangle", Some(object)) => {
                object.mesh.triangles.push(triple(tag, ["v1", "v2", "v3"])?);
            }
            ("component", Some(object)) => object.components.push(placement(tag, self.unit)?),
            ("item", _) => self.items.push(placement(tag, self.unit)?),
            _ => {}
        }
        Some(())
    }
}

fn placement(tag: &BytesStart, unit: f32) -> Option<Placement> {
    let mut place = Affine3A::IDENTITY;
    if let Some(numbers) = attribute(tag, "transform") {
        let numbers: Vec<f32> =
            numbers.split_ascii_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        place = Affine3A::from_cols_array(numbers.as_slice().try_into().ok()?);
        place.translation *= unit;
    }
    Some(Placement { part: part_name(tag, "path"), object: number(tag, "objectid")?, place })
}

/// Length of a unit in mm.
fn unit(name: Option<&str>) -> Option<f32> {
    match name {
        None | Some("millimeter") => Some(1.0),
        Some("micron") => Some(0.001),
        Some("centimeter") => Some(10.0),
        Some("inch") => Some(25.4),
        Some("foot") => Some(304.8),
        Some("meter") => Some(1000.0),
        _ => None,
    }
}

/// An attribute that names a file in the archive.
fn part_name(tag: &BytesStart, name: &str) -> Option<String> {
    Some(attribute(tag, name)?.trim_start_matches('/').into())
}

fn number<T: FromStr>(tag: &BytesStart, name: &str) -> Option<T> {
    attribute(tag, name)?.trim().parse().ok()
}

/// The value of an attribute, whatever its prefix.
fn attribute<'a>(tag: &'a BytesStart, name: &str) -> Option<Cow<'a, str>> {
    let mut attributes = tag.attributes();
    let found = attributes.with_checks(false).flatten().find(|a| a.key.local_name().as_ref() == name)?;
    found.normalized_value(XmlVersion::Implicit1_0).ok()
}

/// Three numbers of a tag.
fn triple<T: FromStr + Copy>(tag: &BytesStart, names: [&str; 3]) -> Option<[T; 3]> {
    let mut numbers = [None; 3];
    for attribute in tag.attributes().with_checks(false).flatten() {
        if let Some(i) = names.iter().position(|&name| name == attribute.key.0) {
            numbers[i] = attribute.value.trim().parse().ok();
        }
    }
    let [a, b, c] = numbers;
    Some([a?, b?, c?])
}
