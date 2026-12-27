//! Exporting and deleting. Neither can be undone, so a person has to say yes first when an agent asks for it.

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

use miniaturist_colours::{MOST_TRIANGLES, for_service};
use miniaturist_figure::{Method, Piece};
use miniaturist_geometry::{
    files::{self, FilamentNumbers, Filaments},
    glam::Vec3,
};
use serde_json::json;

use crate::{
    Answer, Caller, Engine, Picture,
    colours::Coat,
    desk::is_meant,
    disk::write_new,
    facts::{self, Answers, Exported},
    finished::Finished,
    history,
    operations::{Export, Language},
    pictures,
    project::{self, Project, now},
    refused::{Refusal, Refused},
    screen::ORCA_SLICER,
    words::{self, Captions},
    work::{Asks, Before, Doing, Work},
};

impl Engine {
    pub(crate) fn export(&self, input: &Export, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let id = &input.project;
        work.belongs_to(id);
        let folder = input.folder.clone().unwrap_or_else(|| self.folder(id).join("export"));
        if !folder.is_absolute() || folder.is_file() {
            return Err(format!("{} isn't the absolute path of a folder.", folder.display()).into());
        }
        let (finished, approval) = {
            let desk = self.desk(id);
            let _my_turn = self.turn(&desk, work)?;
            let finished = self.finished(id, &desk, work)?;
            is_meant(input.figure.as_deref(), input.colours.as_deref(), &finished.known.slot)?;
            work.step(Doing::Drawing);
            let approval = self.approval(id, &finished, input.language)?;
            (finished, approval)
        };
        let name = &finished.project.name;
        let asks = Asks {
            name: name.clone(),
            folder: Some(folder.clone()),
            open_in_slicer: input.open_in_slicer,
            passed: Some(finished.known.facts.report.passed),
            changes: history::by_agents(&finished.project, Some(&finished.known)),
            before: self.slot_before_agents(id, &finished.project).and_then(|slot| {
                // If only the colours have changed, there is no other figure to show.
                if slot.id() == finished.known.slot.id() {
                    return None;
                }
                Some(Before { figure: slot.id().into(), base_top_mm: slot.facts()?.base_top })
            }),
            ..Asks::default()
        };
        let confirmed = self.confirm(id, &finished.project, by, work, asks)?;

        // Nobody can change the project between the last look at it and the note about the export.
        let (files, triangles) = self.update(id, work, |project| {
            self.unchanged(id, project, &finished.project)?;
            let (files, triangles) = write_files(&folder, &finished, approval, (self.screen.first_slicer)())?;
            let file = files[0].clone();
            let change = Some(project.change_id(project.position));
            project.exports.push(project::Export { time: now(), by: by.clone(), confirmed, file, change });
            Ok((files, triangles))
        })?;
        let (first, kind) = if is_for_service(&finished) { (&files[1], "STL") } else { (&files[0], "3MF") };
        let slicer = input.open_in_slicer.then(|| (self.screen.open_in_slicer)(first));
        let mut texts = vec![format!("Exported \"{name}\":")];
        texts.extend(files.iter().map(|file| format!("- {}", file.display())));
        texts.extend(summary(&finished).iter().map(in_one_line));
        texts.extend(too_many(triangles));
        texts.extend(slicer.map(|slicer| match slicer {
            Some(slicer) => format!("The {kind} file is open in {slicer}."),
            None => format!("No slicer was found on this computer. Open the {kind} file in yours."),
        }));
        let pictures = vec![Picture { name: "picture for approval".into(), file: files[2].clone() }];
        let answers = Answers::of(id, &finished.project, Some(&finished.known));
        let data = facts::data(Exported { answers, files, opened_in: slicer.flatten() });
        Ok(Answer { text: words::lines(texts), data, pictures, ..Answer::default() })
    }

    pub(crate) fn delete_project(&self, id: &str, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let project = self.load(id)?;
        work.belongs_to(id);
        let name = &project.name;
        let asks = Asks { name: name.clone(), ..Asks::default() };
        self.confirm(id, &project, by, work, asks)?;
        self.remove(id, &project, work)?;
        Ok(Answer {
            text: format!("Deleted the project \"{name}\" ({id}) with all its files."),
            data: json!({"deleted": id}),
            ..Answer::default()
        })
    }

    /// Asks a person before an agent goes on, and tells if it asked. Nobody is asked if the call came from a person
    /// or if agents have full control. `seen` is the project that the question is about.
    pub(crate) fn confirm(
        &self,
        id: &str,
        seen: &Project,
        by: &Caller,
        work: &Work,
        asks: Asks,
    ) -> Result<bool, Refused> {
        if *by == Caller::Person || self.full_control() {
            return Ok(false);
        }
        let app = self.address.get().ok_or("Nobody can be asked: the app can't be opened in a browser.")?;
        let address = format!("{app}/#work={}", work.id);
        // From then on, every change takes the question back, and so does a newer question.
        self.while_unchanged(id, seen, || {
            self.works.void_questions(id, "A newer question about this project took its place.");
            work.ask(asks, address.clone())
        })?;
        if !self.pages.is_any_visible() {
            let ticket = self.tickets.give().map_err(|e| format!("Nobody can be asked: {e}."))?;
            (self.screen.show_page)(&format!("{address}&ticket={ticket}"));
        }
        work.wait_for_click(self.times.questions)?;
        Ok(true)
    }

    /// The picture that a person approves, as the content of a PNG file.
    fn approval(&self, id: &str, finished: &Finished, language: Language) -> Result<Vec<u8>, Refused> {
        let Finished { project, known, .. } = finished;
        let (view, captions) = (finished.view()?, Captions::of(known, project, language));
        let mut photos = Vec::new();
        if let Some((photo, cut_out)) = project.photos_in_use().find(|(_, cut_out)| !cut_out.is_empty()) {
            let whole = self.photo(id, photo)?;
            let result = known.photo_results().find(|(name, _)| *name == photo.id).map(|(_, result)| result);
            photos = match result.filter(|result| result.verdict.is_clear()) {
                None => vec![(captions.photo, whole)],
                Some(result) => {
                    let mask = self.mask(id, photo, cut_out)?;
                    let [whole, seen] = pictures::same_side(&whole, &mask, result, &view);
                    vec![(captions.photo, whole), (captions.same_side, seen)]
                }
            };
        }
        pictures::png(pictures::approval(&view, words::approval_views(known), &photos, &captions))
    }
}

/// What a person should know before the figure is printed, each with a title.
fn summary(finished: &Finished) -> Vec<(&'static str, String)> {
    let Finished { project, known, .. } = finished;
    let report = &known.facts.report;
    let found = match words::in_short(report.findings.iter(), &known.facts.standing).join("; ") {
        found if found.is_empty() => found,
        found => format!(": {found}"),
    };
    let mut facts = vec![
        ("Size", words::size(&known.facts)),
        ("Print method", words::method(report.method).into()),
        ("Can it be printed?", format!("Print check {}{found}.", words::print_check(report))),
        ("Does it match the photo?", words::photo_match(known, project)),
        ("Colours", words::print_colours(known)),
        ("Colours from the photo", known.shown.as_ref().map(words::guess).unwrap_or_default()),
        ("Changed on purpose", words::on_purpose(known, project)),
        ("Good to know", words::notes(known, project)),
    ];
    facts.retain(|(_, text)| !text.is_empty());
    facts
}

fn in_one_line((title, text): &(&'static str, String)) -> String {
    let colon = if title.ends_with('?') { "" } else { ":" };
    format!("{title}{colon} {}", text.replace('\n', " "))
}

/// Tells that a file for a print service has more triangles than all of them take.
fn too_many(triangles: usize) -> Option<String> {
    (triangles > MOST_TRIANGLES).then(|| {
        format!("The ZIP file has {triangles} triangles. Some print services take at most {MOST_TRIANGLES}.")
    })
}

/// Whether the first file is the ZIP that print services take for figures in several colours, and no 3MF.
fn is_for_service(Finished { known, .. }: &Finished) -> bool {
    let is_colourful = known.full.is_some() || known.filaments.colours.len() > 1;
    known.facts.report.method == Method::PrintService && is_colourful
}

/// Writes 3MF or ZIP, STL and the picture for approval under names that aren't taken yet. Also tells how many triangles a ZIP
/// has, or 0.
fn write_files(
    folder: &Path,
    finished: &Finished,
    approval: Vec<u8>,
    slicer: Option<&str>,
) -> Result<([PathBuf; 3], usize), Refused> {
    let mesh = &finished.figure.finished;
    let title = &finished.project.name;
    let first = |out: &mut Cursor<Vec<u8>>| {
        if is_for_service(finished) {
            return write_zip(finished, out);
        }
        let notes = words::lines(summary(finished).iter().map(in_one_line));
        if let Coat::Filaments(print) = &finished.coat
            && print.shown.len() > 1
        {
            let numbers = numbers(slicer);
            let filaments = Filaments { colors: &print.shown, triangles: &print.triangles, numbers };
            return files::write_3mf(print.mesh(mesh), Some(filaments), title, &notes, out).map(|()| 0);
        }
        // In a single colour, the file is like any other.
        files::write_3mf(mesh, None, title, &notes, out).map(|()| 0)
    };
    let write = || {
        let (mut three_mf_or_zip, mut stl) = (Cursor::new(Vec::new()), Vec::new());
        let triangles = first(&mut three_mf_or_zip)?;
        files::write_stl(mesh, &mut stl)?;
        let contents = [three_mf_or_zip.into_inner(), stl, approval];
        fs::create_dir_all(folder)?;
        let kind = if is_for_service(finished) { "zip" } else { "3mf" };
        let paths = free_names(folder, title, finished.known.facts.report.passed, kind);
        write_new(&paths, &contents)?;
        Ok((paths, triangles))
    };
    write().map_err(|e: std::io::Error| {
        Refusal::CantSave.because(format!("The files could not be written to {}: {e}.", folder.display()))
    })
}

/// The file for a print service that prints in colour. Any colour is white there: that is what its machines print on.
/// Returns how many triangles it has.
fn write_zip(finished: &Finished, out: &mut Cursor<Vec<u8>>) -> std::io::Result<usize> {
    let Finished { figure, known, project, .. } = finished;
    let (mesh, pieces) = for_service(&figure.finished, &figure.pieces, figure.stand.height_mm);
    if let (Coat::Full(full), Some(chosen)) = (&finished.coat, &known.full) {
        let (cloud, [base, name]) = (full.cloud(), chosen.beside_full());
        let color = |triangle: usize, at: Vec3| match pieces[triangle] {
            Piece::Figure => cloud.color(at),
            Piece::Base => base.0,
            Piece::Name => name.0,
        };
        return files::write_zip(&mesh, color, &project.name, out).map(|()| mesh.triangles.len());
    }
    let filaments = &known.filaments;
    let color = |triangle: usize, _: Vec3| {
        filaments.colours[filaments.of(pieces[triangle])].map_or([255; 3], |colour| colour.0)
    };
    files::write_zip(&mesh, color, &project.name, out).map(|()| mesh.triangles.len())
}

/// How the 3MF tells the filaments. No way suits all slicers, so it is that of the first one on this computer.
fn numbers(slicer: Option<&str>) -> FilamentNumbers {
    if slicer == Some(ORCA_SLICER) { FilamentNumbers::Orca } else { FilamentNumbers::Prusa }
}

/// Paths for the first file, which is of this kind, STL and PNG that don't exist yet. A number tells them from files that are already there.
fn free_names(folder: &Path, title: &str, passed: bool, kind: &str) -> [PathBuf; 3] {
    let title = title.replace(['/', '\\', ':'], "-");
    // A dot at the beginning would hide the files.
    let title = title.trim_start_matches('.');
    let title = if title.is_empty() { "figure" } else { title };
    let warning = if passed { "" } else { "-not-passed" };
    let mut number = 1;
    loop {
        let numbered = if number == 1 { title.to_owned() } else { format!("{title}-{number}") };
        let paths = [kind, "stl", "png"].map(|kind| folder.join(format!("{numbered}{warning}.{kind}")));
        if !paths.iter().any(|path| path.exists()) {
            return paths;
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orca_slicer_gets_colours_in_its_own_way() {
        let orca = |slicer| numbers(slicer) == FilamentNumbers::Orca;
        assert!(orca(Some("OrcaSlicer")) && !orca(Some("BambuStudio")) && !orca(None));
    }

    #[test]
    fn a_file_that_a_print_service_may_refuse_says_so() {
        assert_eq!(too_many(200_000), None);
        assert!(too_many(200_002).unwrap().contains("has 200002 triangles"));
    }

    #[test]
    fn exported_files_are_named_after_the_project() {
        let folder = tempfile::tempdir().unwrap();
        let name = |title| free_names(folder.path(), title, true, "3mf")[0].file_name().unwrap().to_owned();
        fs::write(folder.path().join("Luna.png"), "").unwrap();
        for (title, file) in [
            ("Luna", "Luna-2.3mf"),
            ("Luna / Rex", "Luna - Rex.3mf"),
            (".Luna", "Luna-2.3mf"),
            ("...", "figure.3mf"),
        ] {
            assert_eq!(name(title), file);
        }
    }
}
