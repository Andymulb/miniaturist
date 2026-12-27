//! What a change of the stand, the base or the name would lead to, while somebody still drags or slides.

use miniaturist_figure::{FigureError, FindingKind};
use schemars::JsonSchema;
use serde::Serialize;

use crate::{
    Engine, base, changes,
    facts::StandingFact,
    operations::Operation,
    refused::{Refusal, Refused},
};

/// What a change would lead to. Everything is empty if nobody can tell: there is no figure yet, or more would change than how
/// it stands.
#[derive(Debug, Default, Serialize, JsonSchema)]
pub(crate) struct WhatIf {
    /// How the figure would stand, with its base and name.
    pub standing: Option<StandingFact>,
    /// What would be wrong with that. The rest of the print check isn't among it.
    pub problems: Vec<FindingKind>,
    /// Moves the figure as it is shown to where it would stand: three columns of a matrix that turns it, and then how far
    /// it moves in mm. Legs that get longer or shorter are left out.
    pub way: Option<[f32; 12]>,
    /// Why the change would be refused.
    pub refusal: Option<Refusal>,
}

impl WhatIf {
    fn refused(refused: Refused) -> Self {
        Self { refusal: Some(refused.reason), ..Self::default() }
    }
}

impl Engine {
    /// Tries a change out in memory. Neither the project nor its files change. `None` for operations that change more than
    /// how the figure stands. The first answer after a start of the engine takes seconds.
    pub(crate) fn what_if(&self, operation: &Operation) -> Option<WhatIf> {
        let id = match operation {
            Operation::SetBase(input) => &input.project,
            Operation::ChangeSettings(input) => &input.project,
            _ => return None,
        };
        Some(self.try_change(id, operation).unwrap_or_else(WhatIf::refused))
    }

    fn try_change(&self, id: &str, operation: &Operation) -> Result<WhatIf, Refused> {
        let project = self.load(id)?;
        let mut state = project.state().clone();
        match operation {
            Operation::SetBase(input) => base::edit(&mut state.recipe, input)?,
            Operation::ChangeSettings(input) => changes::edit(&project, &mut state, input)?,
            _ => return Ok(WhatIf::default()),
        };
        let slot = self.slot(id, &project);
        let model = project.model().filter(|_| state.model == project.state().model);
        let (Some(shown), Some(model)) = (slot.facts(), model) else { return Ok(WhatIf::default()) };
        let model = self.raw_model(id, model)?;
        let trial = match self.workshop.what_if(&model, &project.state().recipe, &state.recipe) {
            None => return Ok(WhatIf::default()),
            Some(trial) => trial.map_err(|e: FigureError| Refused::from(e))?,
        };
        Ok(WhatIf {
            standing: Some(StandingFact::of(&trial.standing, &state.recipe)),
            problems: trial.findings,
            way: Some((trial.stand.way() * shown.stand.way().inverse()).to_cols_array()),
            refusal: None,
        })
    }
}
