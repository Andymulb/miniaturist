use std::io::{Cursor, Read, Write};

use glam::Vec3;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{
    read::{MISSING, TOO_MANY},
    *,
};
use crate::{Mesh, files::Fault};

const TRIANGLE: &str = r#"<mesh>
    <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y=" 0 " z='0'/><vertex x="0" y="1e0" z="0"/></vertices>
    <triangles><triangle v1="0" v2="1" v3="2" pid="1"/></triangles>
</mesh>"#;

/// An archive whose main part is `model`, with some other files.
fn package(model: &str, others: &[(&str, &str)]) -> Vec<u8> {
    let relations = format!(
        r#"<?xml version="1.0"?><Relationships>
            <Relationship Target="/thumbnail.png" Id="a" Type="thumbnail"/>
            <Relationship Target="/3D/main.model" Id="b" Type="{MAIN_PART}"/>
        </Relationships>"#
    );
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [(RELATIONS, relations.as_str()), ("3D/main.model", model)].iter().chain(others) {
        archive.start_file(*name, SimpleFileOptions::default()).unwrap();
        archive.write_all(content.as_bytes()).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

fn read_model(model: &str) -> Result<Mesh, Fault> {
    read(&package(model, &[]))
}

fn reason(model: &str) -> String {
    match read_model(model) {
        Err(Fault::Broken(reason)) => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn puts_objects_from_other_parts_in_their_place() {
    let main = r#"<?xml version="1.0" encoding="UTF-8"?>
        <model unit="millimeter" xmlns:p="production">
            <metadata name="Title">Two &amp; more</metadata>
            <resources><object id="2"><components>
                <component p:path="/3D/Objects/part.model" objectid="1" transform="0 1 0 -1 0 0 0 0 1 5 0 0"/>
                <component p:path="/3D/Objects/part.model" objectid="3"/>
            </components></object></resources>
            <build><item objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 7"/></build>
        </model>"#;
    let part = format!(
        r#"<model unit="inch"><resources>
            <object id="1" type="model">{TRIANGLE}</object>
            <object id="3" type="other">{TRIANGLE}</object>
        </resources><build><item objectid="1"/></build></model>"#
    );
    let mesh = read(&package(main, &[("3D/Objects/part.model", &part)])).unwrap();
    assert_eq!(mesh.positions, [[5.0, 0.0, 7.0], [5.0, 25.4, 7.0], [-20.4, 0.0, 7.0]].map(Vec3::from));
    assert_eq!(mesh.triangles, [[0, 1, 2]]);

    let missing = read(&package(main, &[]));
    assert!(
        matches!(missing, Err(Fault::Broken(reason)) if reason.starts_with("3D/Objects/part.model in it"))
    );
}

#[test]
fn leaves_out_parts_that_only_change_how_others_are_printed() {
    let main = format!(
        r#"<model><resources><object id="1">{TRIANGLE}</object><object id="2">{TRIANGLE}</object>
            <object id="3"><components>
                <component objectid="1"/><component objectid="2"/><component objectid="1"/>
            </components></object>
        </resources><build><item objectid="3"/><item objectid="2"/></build></model>"#
    );
    let settings = r#"<config><object id="3">
        <part id="1" subtype="normal_part"><metadata key="name" value="Cat"/></part>
        <part id="2" subtype="support_blocker"/><part id="1" subtype="modifier_part"/>
    </object></config>"#;
    let count = |others| read(&package(&main, others)).unwrap().triangles.len();
    assert_eq!(count(&[]), 4);
    assert_eq!(count(&[("Metadata/model_settings.config", settings)]), 2);
}

#[test]
fn says_what_is_wrong() {
    let model = format!(
        r#"<model><resources><object id="1">{TRIANGLE}</object></resources><build><item objectid="1"/></build></model>"#
    );
    assert_eq!(read_model(&model).unwrap().triangles.len(), 1);
    let changed = |from, to| reason(&model.replace(from, to));
    assert_eq!(changed("item objectid=\"1\"", "item objectid=\"5\""), MISSING);
    assert_eq!(changed("v3=\"2\"", "v3=\"3\""), "a face refers to point 4, but there are only 3");
    assert_eq!(changed("1e0", "1,0"), "one of its lines makes no sense: vertex x=\"0\" y=\"1,0\" z=\"0\"");
    assert_eq!(
        changed("<model>", "<model unit=\"mile\">"),
        "one of its lines makes no sense: model unit=\"mile\""
    );
    assert_eq!(changed("</build></model>", "</build>"), "3D/main.model in it ends early");
    assert!(changed("</mesh>", "</mush>").starts_with("3D/main.model in it is damaged: "));

    let bytes = package(&model, &[]);
    assert!(
        matches!(read(&bytes[..bytes.len() / 2]), Err(Fault::Broken(reason)) if reason.contains("incomplete"))
    );
}

#[test]
fn refuses_tricks() {
    let entities = r#"<!DOCTYPE model [<!ENTITY a "&b;&b;">]><model/>"#;
    assert_eq!(reason(entities), "3D/main.model in it has a DOCTYPE, which 3MF forbids");
    assert_eq!(reason(&"<a>".repeat(1000)), "3D/main.model in it has more than 100 tags inside each other");
    assert_eq!(reason(&" ".repeat(10_000_000)), "it unpacks to far more than a model needs");
    assert_eq!(reason(&"<a/>".repeat(10_000_000)), "it unpacks to far more than a model needs");
    assert_eq!(reason(&"<object id=\"1\"/>".repeat(200_000)), TOO_MANY);

    let build = "<build><item objectid=\"1\"/></build>";
    let endless = format!("<model><object id=\"1\"><component objectid=\"1\"/></object>{build}</model>");
    assert_eq!(reason(&endless), TOO_MANY);
    // Every object holds the next one ten times.
    let object = |id| {
        format!("<object id=\"{id}\">{}</object>", format!("<component objectid=\"{}\"/>", id + 1).repeat(10))
    };
    let objects: String = (1..30).map(object).collect();
    assert_eq!(reason(&format!("<model>{objects}{build}</model>")), TOO_MANY);
}

#[test]
fn writes_any_title_and_description() {
    let mesh = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::Y / 3.0], vec![[0, 1, 2]]);
    let mut file = Cursor::new(Vec::new());
    write_3mf(&mesh, None, "Tom & <Jerry>\u{b}\u{ffff}", "\"small\"", &mut file).unwrap();
    assert_eq!(read(file.get_ref()).unwrap(), mesh);

    let mut xml = String::new();
    let mut archive = ZipArchive::new(file).unwrap();
    archive.by_name("3D/3dmodel.model").unwrap().read_to_string(&mut xml).unwrap();
    for part in [
        r#"<metadata name="Title">Tom &amp; &lt;Jerry&gt;</metadata>"#,
        r#"<metadata name="Description">&quot;small&quot;</metadata>"#,
    ] {
        assert!(xml.contains(part), "{xml}");
    }
}

/// What a coloured file holds, read without any code of the app: points, triangles, and for each triangle the colour of its
/// colour group and the number of its filament.
struct Colored {
    points: Vec<[f64; 3]>,
    triangles: Vec<[usize; 3]>,
    colors: Vec<String>,
    numbers: Vec<String>,
}

fn read_colored(file: &[u8], attribute: &str) -> Colored {
    let mut xml = String::new();
    let mut archive = ZipArchive::new(Cursor::new(file)).unwrap();
    archive.by_name("3D/3dmodel.model").unwrap().read_to_string(&mut xml).unwrap();
    let value = |tag: &str, name: &str| {
        let from =
            tag.find(&format!(" {name}=\"")).unwrap_or_else(|| panic!("{name} in {tag}")) + name.len() + 3;
        tag[from..].split('"').next().unwrap().to_owned()
    };
    let tags = |name: &str| {
        let begin = format!("<{name} ");
        xml.split('>')
            .filter_map(|part| part.find(&begin).map(|from| part[from..].to_owned()))
            .collect::<Vec<_>>()
    };
    let palette: Vec<String> = tags("m:color").iter().map(|tag| value(tag, "color")).collect();
    let (object, group) = (&tags("object")[0], &tags("m:colorgroup")[0]);
    assert_eq!(value(object, "pid"), value(group, "id"));
    let triangles = tags("triangle");
    let number = |tag: &str, name: &str| value(tag, name).parse::<usize>().unwrap();
    Colored {
        points: tags("vertex")
            .iter()
            .map(|tag| ["x", "y", "z"].map(|name| value(tag, name).parse().unwrap()))
            .collect(),
        triangles: triangles.iter().map(|tag| ["v1", "v2", "v3"].map(|name| number(tag, name))).collect(),
        colors: triangles
            .iter()
            .inspect(|tag| assert_eq!(value(tag, "pid"), value(group, "id")))
            .map(|tag| palette[number(tag, "p1")].clone())
            .collect(),
        numbers: triangles.iter().map(|tag| value(tag, attribute)).collect(),
    }
}

/// A closed bar of four cubes in a row, each with a filament of its own. They share their points, so it is one body.
fn bar() -> (Mesh, Vec<u8>) {
    let ring = [[0, 0], [1, 0], [1, 1], [0, 1]];
    let point = |x: u32| ring.map(|[y, z]| Vec3::new(x as f32, y as f32, z as f32) / 3.0);
    let side = |x: u32, i: u32| [i, (i + 1) % 4, (i + 1) % 4 + 4, i + 4].map(|point| point + 4 * x);
    let sides = (0..4).flat_map(|x| (0..4).map(move |i| (x as u8, side(x, i))));
    let ends = [(0, [3, 2, 1, 0]), (3, [16, 17, 18, 19])];
    let halves = |(filament, [a, b, c, d]): (u8, [u32; 4])| [([a, b, c], filament), ([a, c, d], filament)];
    let (triangles, filaments) = sides.chain(ends).flat_map(halves).unzip();
    (Mesh::new((0..5).flat_map(point).collect(), triangles), filaments)
}

#[test]
fn every_triangle_tells_its_color_and_its_filament() {
    let (mesh, triangles) = bar();
    let colors = [[0x8b, 0x5a, 0x34], [0xf0, 0xee, 0xe8], [0x26, 0x26, 0x26], [0, 9, 255]];
    let expected = [("#8B5A34", "4"), ("#F0EEE8", "8"), ("#262626", "0C"), ("#0009FF", "1C")];
    for (numbers, attribute) in
        [(FilamentNumbers::Prusa, "slic3rpe:mmu_segmentation"), (FilamentNumbers::Orca, "paint_color")]
    {
        let filaments = Filaments { colors: &colors, triangles: &triangles, numbers };
        let written = || {
            let mut file = Cursor::new(Vec::new());
            write_3mf(&mesh, Some(filaments), "Mo", "1 brown", &mut file).unwrap();
            file.into_inner()
        };
        let file = written();
        assert!(file == written(), "the same figure gives the same file");
        let Colored { points, triangles: corners, colors, numbers } = read_colored(&file, attribute);
        for (i, &filament) in triangles.iter().enumerate() {
            let (color, number) = expected[usize::from(filament)];
            assert_eq!((colors[i].as_str(), numbers[i].as_str()), (color, number));
        }
        // Every edge belongs to two triangles, which pass it in opposite directions.
        let edges: Vec<_> = corners.iter().flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]).collect();
        assert!(edges.iter().all(|&(a, b)| {
            [(a, b), (b, a)].iter().all(|edge| edges.iter().filter(|other| *other == edge).count() == 1)
        }));
        let volume = |[a, b, c]: &[usize; 3]| {
            let [a, b, c] = [points[*a], points[*b], points[*c]];
            let cross = [b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]];
            (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0
        };
        assert!((corners.iter().map(volume).sum::<f64>() - 4.0 / 27.0).abs() < 1e-6);
        assert_eq!(read(&file).unwrap(), mesh);
    }
}
