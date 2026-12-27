//! Operations that only show how things are.

use std::{fs, time::SystemTime};

use miniaturist_geometry::picture::Paint;
use serde_json::json;

use crate::{
    Answer, Engine, Picture,
    changes::needed,
    disk::fingerprint,
    facts::{self, Answers, PhotoAnswer, ProjectLine, ProjectList, RawModel},
    finished::{Finished, Known, no_model},
    id,
    next::{advice, advice_without_model},
    operations::Look,
    pictures::{self, Side, View},
    project::{self, CutOut, Project},
    refused::Refused,
    repairs::on_figure,
    words::{self, About, day_and_time, mm},
    work::{Doing, Work},
};

/// Most directions in one answer. With more, the pictures get too small to judge anything.
const MOST_SIDES: usize = 9;

/// Changes that get_project tells in words. Its data holds some more.
const LAST_CHANGES: usize = 8;

impl Engine {
    pub(crate) fn list_projects(&self) -> Result<Answer, Refused> {
        let entries = fs::read_dir(self.home()).map_err(|e| format!("The projects can't be read: {e}."))?;
        let mut projects: Vec<(SystemTime, String)> = entries
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().into_string().ok().filter(|name| id::is_valid(name))?;
                Some((fs::metadata(entry.path().join(project::FILE)).ok()?.modified().ok()?, id))
            })
            .collect();
        projects.sort_by(|a, b| b.cmp(a));
        let projects = projects.iter().map(|(_, id)| self.in_one_line(id));
        let (mut lines, projects): (Vec<_>, Vec<_>) = projects.unzip();
        if lines.is_empty() {
            lines.push("There are no projects yet. create_project starts one.".into());
        }
        let data = facts::data(ProjectList { projects });
        Ok(Answer { text: lines.join("\n"), data, ..Answer::default() })
    }

    fn in_one_line(&self, id: &str) -> (String, ProjectLine) {
        let project = match self.load(id) {
            Ok(project) => project,
            Err(Refused { text: problem, .. }) => {
                return (format!("{id}: {problem}"), ProjectLine::Damaged { project: id.into(), problem });
            }
        };
        let (known, has_model) = (self.known(id, &project), project.model().is_some());
        let drafts = self.drafts(id, &project).map_or(0, |set| set.numbers().len());
        let state = match &known {
            _ if !has_model && drafts > 0 => format!("No 3D model yet. Drafts to choose from: {drafts}."),
            _ if !has_model => "No 3D model yet.".into(),
            None => "Not checked yet.".into(),
            Some(known) => {
                let photo = words::in_a_word(known, &project).map(|told| format!("; {told}"));
                format!(
                    "Print check {}{}.",
                    words::print_check(&known.facts.report),
                    photo.unwrap_or_default()
                )
            }
        };
        let changed = project.history[project.position].time;
        let recipe = &project.state().recipe;
        let line = format!(
            "{id}: \"{}\", {} high, last changed {}. {state}",
            project.name,
            mm(recipe.height_mm),
            day_and_time(changed)
        );
        let report = known.as_ref().map(|known| &known.facts.report);
        let warnings = known.as_ref().map_or(0, Known::warnings);
        let facts = ProjectLine::Readable {
            project: id.into(),
            name: project.name.clone(),
            changed,
            state,
            height_mm: recipe.height_mm,
            method: recipe.method,
            has_model,
            drafts,
            passed: report.map(|report| report.passed),
            problems: report.map_or(0, |report| report.findings.len() - warnings),
            warnings,
            photo_answer: PhotoAnswer::of(&project, known.as_ref()),
        };
        (line, facts)
    }

    pub(crate) fn get_project(&self, id: &str) -> Result<Answer, Refused> {
        let project = self.load(id)?;
        let known = self.known(id, &project);
        let mut texts = vec![self.describe(id, &project, known.as_ref())];
        if let Some(known) = &known {
            texts.extend([
                words::answers(known, &project, About::Everything),
                words::notes_and_calls(known, &project),
            ]);
        }
        let answers = if project.model().is_some() {
            Answers::of(id, &project, known.as_ref())
        } else {
            Answers::without_model(id, &project, self.way_to_model(id, &project))
        };
        let drafts = self.drafts(id, &project).map(|set| set.facts(&project)).unwrap_or_default();
        let running = self.works.running(id);
        texts.push(match &running {
            Some((work, step, progress)) => format!(
                "Somebody works on it right now: {}. wait for the work \"{work}\" to see the result.",
                words::doing(*step, progress.as_ref())
            ),
            None if project.model().is_none() => advice_without_model(id, &answers.next[0]),
            None => advice(&project, known.as_ref()),
        });
        let work = running.map(|(work, ..)| work);
        let own = self.filaments();
        let data = facts::project(answers, &project, known.as_ref(), drafts, own.as_deref(), work);
        Ok(Answer { text: words::lines(texts), data: facts::data(data), ..Answer::default() })
    }

    pub(crate) fn check_print(&self, id: &str, work: &Work) -> Result<Answer, Refused> {
        self.show(id, work, About::Printing, |finished| {
            let problems = finished.known.problems();
            let places: Vec<_> = problems.iter().map(|(id, it)| (id.clone(), it.at)).collect();
            if places.is_empty() {
                return Ok(Vec::new());
            }
            let picture = View::of(&finished.figure.finished)?.with_places(&places);
            Ok(vec![finished.known.slot.picture("problems", "where the problems are", picture)?])
        })
    }

    pub(crate) fn compare_with_photos(&self, id: &str, work: &Work) -> Result<Answer, Refused> {
        if self.load(id)?.compared_photos().is_empty() {
            return Err("There is no photo with a cut-out to compare with. add_files takes photos, and cut_out takes a \
                        cut-out for a photo in which no subject was found."
                .into());
        }
        self.show(id, work, About::Photos, |finished| {
            let Finished { project, figure, known, .. } = finished;
            let subject = figure.stand.set_up(&figure.subject);
            let compared = known.photo_results().map(|(name, result)| {
                let mut photos = project.photos_in_use();
                let (photo, cut_out) =
                    photos.find(|(photo, _)| photo.id == name).ok_or("The photo is gone.")?;
                let (pixels, mask) = (self.photo(id, photo)?, self.mask(id, photo, cut_out)?);
                let picture = pictures::compared(&pixels, &mask, result, &subject);
                let file = format!("compared-{}", fingerprint(format!("{:?}", (&photo.file, cut_out))));
                known.slot.picture(&file, &format!("{name} and the figure from the same side"), picture)
            });
            compared.collect()
        })
    }

    pub(crate) fn look(&self, input: &Look, work: &Work) -> Result<Answer, Refused> {
        if input.from.len() > MOST_SIDES || input.from.iter().any(|turn| !turn.is_finite()) {
            return Err(format!("Name up to {MOST_SIDES} directions in degrees.").into());
        }
        if input.raw_model {
            return self.look_at_raw_model(input, work);
        }
        if let Some(place) = input.close_up {
            needed("radius_mm", Some(place.radius_mm), 0.5, 300.0)?;
        }
        let mut sides: Vec<_> = input.from.iter().map(|turn| Side::around(*turn)).collect();
        let mut beside = None;
        let shown = self.show(&input.project, work, About::Everything, |finished| {
            let view = View { close_up: input.close_up, ..finished.view()? };
            if let Some(place) = input.close_up {
                beside = words::beside(place.at.into(), &finished.figure);
                let facing = Side::facing(on_figure(place.at.into(), finished)?, view.bounds);
                if sides.is_empty() {
                    sides = [-40.0, 0.0, 40.0].map(|more| Side::around(facing + more)).into();
                }
            } else if sides.is_empty() {
                sides = Side::four().into();
            }
            let name = if input.close_up.is_some() { "close-up of the figure" } else { "figure" };
            let file =
                format!("look-{}", fingerprint(format!("{:?}", (input, finished.known.slot.colours_id()))));
            let sides: Vec<_> = sides.into_iter().map(|side| view.with_scale(side)).collect();
            Ok(vec![finished.known.slot.picture(&file, name, view.from(&sides))?])
        })?;
        Ok(Answer { text: words::lines([beside.unwrap_or_default(), shown.text]), ..shown })
    }

    /// Shows the model in use as it came. This works even if no figure comes out of it.
    fn look_at_raw_model(&self, input: &Look, work: &Work) -> Result<Answer, Refused> {
        if input.close_up.is_some() {
            return Err("The raw model is only shown as a whole. Look closely at the finished figure.".into());
        }
        let id = &input.project;
        work.belongs_to(id);
        let desk = self.desk(id);
        let _my_turn = self.turn(&desk, work)?;
        let project = self.load(id)?;
        let (mesh, model) = (self.model(id, &project)?, project.model().ok_or_else(|| no_model(id))?);
        work.step(Doing::Drawing);
        let sides: Vec<_> = input.from.iter().map(|turn| Side::around(*turn)).collect();
        let sides = if sides.is_empty() { Side::four().into() } else { sides };
        let paint = if mesh.colors.is_empty() { Paint::Clay } else { Paint::Colors };
        let picture = View { paint, ..View::of(&mesh)? }.from(&sides);
        let picture = self.slot(id, &project).picture(
            &format!("look-{}", fingerprint(format!("{input:?}"))),
            "raw model",
            picture,
        )?;
        let triangles = mesh.triangles.len();
        Ok(Answer {
            text: format!(
                "This is {} as it came ({}), with {triangles} triangles.",
                model.id, model.original
            ),
            data: json!(RawModel { project: id.clone(), model: model.id.clone(), triangles }),
            pictures: vec![picture],
            ..Answer::default()
        })
    }

    /// Answers with the figure as it is now.
    fn show(
        &self,
        id: &str,
        work: &Work,
        about: About,
        pictures: impl FnOnce(&Finished) -> Result<Vec<Picture>, Refused>,
    ) -> Result<Answer, Refused> {
        work.belongs_to(id);
        let desk = self.desk(id);
        let _my_turn = self.turn(&desk, work)?;
        let finished = self.finished(id, &desk, work)?;
        work.step(Doing::Drawing);
        let pictures = pictures(&finished)?;
        let text = words::lines(words::report(&finished.project, &finished.known, about));
        let data = facts::data(Answers::of(id, &finished.project, Some(&finished.known)));
        Ok(Answer { text, data, pictures, ..Answer::default() })
    }

    /// Files, settings and the last changes.
    fn describe(&self, id: &str, project: &Project, known: Option<&Known>) -> String {
        let state = project.state();
        let models = project.models.iter().map(|model| {
            let used = if state.model.as_ref() == Some(&model.id) { ", in use" } else { "" };
            match &model.made_from {
                Some(from) => {
                    format!("{} (made from draft {} of {}{used})", model.id, from.draft, from.photo)
                }
                None => format!("{} ({}{used})", model.id, model.original),
            }
        });
        let photos = project.photos_in_use().map(|(photo, cut_out)| {
            let shows = match cut_out {
                CutOut::File(_) => "with a cut-out of its own".into(),
                CutOut::Subjects(numbers) if numbers.is_empty() => "without a cut-out".into(),
                CutOut::Subjects(numbers) => {
                    format!("subject {} of {}", words::list(numbers), photo.subjects.len())
                }
            };
            let file = self.folder(id).join("photos").join(&photo.file);
            format!("{} ({}, {shows}, {})", photo.id, photo.original, file.display())
        });
        let mut lines = vec![
            format!("\"{}\" with the id {id}, started {}.", project.name, day_and_time(project.created)),
            format!("Models: {}.", words::list(models)),
            format!("Photos: {}.", words::list(photos)),
            words::settings(&state.recipe),
            words::own_filaments(self.filaments().as_deref()),
            words::repairs(&state.recipe, known.map(|known| &known.facts.stand)),
            "Last changes:".into(),
        ];
        let last = (0..=project.position).rev().take(LAST_CHANGES);
        lines.extend(last.map(|index| {
            let change = &project.history[index];
            let (id, time) = (project.change_id(index), day_and_time(change.time));
            format!("- {id}: {time} {} ({})", change.what, change.by.name())
        }));
        let undone = project.history.len() - 1 - project.position;
        if undone > 0 {
            lines.push(format!("Undone changes that can be brought back: {undone}."));
        }
        if let Some(export) = project.exports.last() {
            let confirmed = if export.confirmed { ", confirmed by a person" } else { "" };
            let changed = match project.changed_since_export() {
                Some(true) => " The figure has changed since then.",
                _ => "",
            };
            lines.push(format!(
                "Last export: {} {} ({}{confirmed}).{changed}",
                day_and_time(export.time),
                export.file.display(),
                export.by.name(),
            ));
        }
        words::lines(lines)
    }
}
