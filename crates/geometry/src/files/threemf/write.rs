use std::io::{self, BufWriter, Seek, Write};

use quick_xml::escape::escape;
use zip::{DateTime, ZipWriter, write::SimpleFileOptions};

use super::{MAIN_PART, RELATIONS};
use crate::Mesh;

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;
/// The namespaces of the colours and of PrusaSlicer. Bambu Studio only finds the colours if their prefix is "m".
const NAMESPACES: &str = r#" xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02" xmlns:slic3rpe="http://schemas.slic3r.org/3mf/2017/06""#;

/// The filaments of a print in several colours.
#[derive(Clone, Copy, Debug)]
pub struct Filaments<'a> {
    /// Their colours in sRGB. The first one is filament 1.
    pub colors: &'a [[u8; 3]],
    /// For each triangle of the mesh the place of its filament in `colors`.
    pub triangles: &'a [u8],
    /// Whose way of telling the filament of a triangle the file uses.
    pub numbers: FilamentNumbers,
}

/// No single file suits all slicers. Each of these also holds the colours themselves, in the standard way that Bambu
/// Studio reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilamentNumbers {
    /// For PrusaSlicer. Bambu Studio leaves them alone and asks which filament has which colour.
    Prusa,
    /// For OrcaSlicer. Bambu Studio would lose the colours over them, and strict readers refuse them.
    Orca,
}

impl FilamentNumbers {
    /// The attribute of a triangle that holds them.
    fn attribute(self) -> &'static str {
        match self {
            Self::Prusa => "slic3rpe:mmu_segmentation",
            Self::Orca => "paint_color",
        }
    }
}

/// How slicers write that a whole triangle has one filament, counted from 0.
fn number(filament: u8) -> String {
    match filament {
        0 => "4".into(),
        1 => "8".into(),
        more => format!("{:X}C", more - 2),
    }
}

/// Writes a 3MF with one object in millimetres. Slicers show title and description. With filaments, each triangle tells
/// its colour. The mesh stays one body, so there can't be a gap between two colours.
pub fn write_3mf(
    mesh: &Mesh,
    filaments: Option<Filaments>,
    title: &str,
    description: &str,
    out: impl Write + Seek,
) -> io::Result<()> {
    let mut archive = ZipWriter::new(out);
    // Without the time of writing, the same model always gives the same file. Level 3 takes less than half the time of
    // the usual 6, and the file is only 5 % larger.
    let options =
        SimpleFileOptions::default().last_modified_time(DateTime::default()).compression_level(Some(3));

    archive.start_file("[Content_Types].xml", options)?;
    write!(
        archive,
        r#"{HEAD}
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>"#
    )?;
    archive.start_file(RELATIONS, options)?;
    write!(
        archive,
        r#"{HEAD}
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Target="/3D/3dmodel.model" Id="model" Type="{MAIN_PART}"/>
</Relationships>"#
    )?;
    archive.start_file("3D/3dmodel.model", options)?;
    write_model(mesh, filaments, title, description, BufWriter::new(&mut archive))?;
    archive.finish()?;
    Ok(())
}

fn write_model(
    mesh: &Mesh,
    filaments: Option<Filaments>,
    title: &str,
    description: &str,
    mut out: impl Write,
) -> io::Result<()> {
    let [title, description] = [title, description].map(xml_text);
    let namespaces = if filaments.is_some() { NAMESPACES } else { "" };
    let (colors, of_object) = filaments
        .map_or_else(Default::default, |filaments| (color_group(filaments), r#" pid="2" pindex="0""#));
    write!(
        out,
        r#"{HEAD}
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"{namespaces}>
<metadata name="Title">{title}</metadata>
<metadata name="Description">{description}</metadata>
<resources>{colors}<object id="1" type="model" name="{title}"{of_object}><mesh><vertices>"#
    )?;
    for point in &mesh.positions {
        writeln!(out, r#"<vertex x="{}" y="{}" z="{}"/>"#, point.x, point.y, point.z)?;
    }
    writeln!(out, "</vertices><triangles>")?;
    let of_filament = filaments.map(of_filament).unwrap_or_default();
    for (i, [a, b, c]) in mesh.triangles.iter().enumerate() {
        let more = filaments.map_or("", |filaments| &of_filament[usize::from(filaments.triangles[i])]);
        writeln!(out, r#"<triangle v1="{a}" v2="{b}" v3="{c}"{more}/>"#)?;
    }
    writeln!(out, "</triangles></mesh></object></resources>")?;
    writeln!(out, r#"<build><item objectid="1"/></build></model>"#)?;
    out.flush()
}

/// The list of colours, which the triangles then refer to.
fn color_group(filaments: Filaments) -> String {
    let color = |[r, g, b]: &[u8; 3]| format!(r##"<m:color color="#{r:02X}{g:02X}{b:02X}"/>"##);
    let colors: String = filaments.colors.iter().map(color).collect();
    format!(r#"<m:colorgroup id="2">{colors}</m:colorgroup>"#)
}

/// What a triangle of each filament says about it.
fn of_filament(filaments: Filaments) -> Vec<String> {
    let attribute = filaments.numbers.attribute();
    let text = |filament| format!(r#" pid="2" p1="{filament}" {attribute}="{}""#, number(filament));
    (0..filaments.colors.len() as u8).map(text).collect()
}

/// Text ready to be put into XML, which has no way to write most control characters and two others.
fn xml_text(text: &str) -> String {
    let fits =
        |c: &char| matches!(c, '\n' | '\t') || !(c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'));
    escape(text.chars().filter(fits).collect::<String>()).into()
}
