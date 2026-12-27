//! The slow work behind the engine: making figures and comparing them with photos.

use std::sync::{Arc, Mutex};

use miniaturist_compare::{CompareError, Comparison, PhotoOutline, compare};
use miniaturist_figure::{Figure, FigureError, Maker, Recipe, Step, Trial};
use miniaturist_geometry::Mesh;

use crate::work::lock;

/// The app uses [`RealWorkshop`]. Tests of projects, undo and background work use one that answers at once.
pub(crate) trait Workshop: Send + Sync {
    /// Makes the figure of a recipe. `begins` is called before each step, and stops the work if it returns false.
    fn make(
        &self,
        model: &Arc<Mesh>,
        recipe: &Recipe,
        begins: &dyn Fn(Step) -> bool,
    ) -> Result<Figure, FigureError>;

    /// How a figure of the recipe would stand. `now` is the recipe of the figure that is shown. `None` if this would be
    /// another body. After a start of the engine, the first answer takes seconds, and if the figure is being made, it waits.
    fn what_if(&self, model: &Arc<Mesh>, now: &Recipe, recipe: &Recipe)
    -> Option<Result<Trial, FigureError>>;

    /// Compares the figure without its base with the photos.
    fn compare(
        &self,
        subject: &Mesh,
        photos: &[PhotoOutline],
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Comparison, CompareError>;
}

/// How many makers are kept. Each remembers one model in all its steps, which takes a lot of memory.
const MAKERS: usize = 2;

/// Does the work with the crates for the figure and the comparison.
#[derive(Default)]
pub(crate) struct RealWorkshop {
    /// The makers used last with their models, the newest first.
    makers: Mutex<Vec<(Arc<Mesh>, SharedMaker)>>,
}

type SharedMaker = Arc<Mutex<Maker>>;

impl RealWorkshop {
    /// The maker of this model, from now on the newest.
    fn maker(&self, model: &Arc<Mesh>) -> SharedMaker {
        let mut makers = lock(&self.makers);
        let known = makers.iter().position(|(its, _)| Arc::ptr_eq(its, model));
        let maker = known.map(|position| makers.remove(position).1);
        let maker = maker.unwrap_or_else(|| Arc::new(Mutex::new(Maker::new(model.clone()))));
        makers.insert(0, (model.clone(), maker.clone()));
        makers.truncate(MAKERS);
        maker
    }
}

impl Workshop for RealWorkshop {
    fn make(
        &self,
        model: &Arc<Mesh>,
        recipe: &Recipe,
        begins: &dyn Fn(Step) -> bool,
    ) -> Result<Figure, FigureError> {
        // Other models don't have to wait meanwhile.
        lock(&self.maker(model)).make(recipe, begins)
    }

    fn what_if(
        &self,
        model: &Arc<Mesh>,
        now: &Recipe,
        recipe: &Recipe,
    ) -> Option<Result<Trial, FigureError>> {
        lock(&self.maker(model)).what_if(now, recipe)
    }

    fn compare(
        &self,
        subject: &Mesh,
        photos: &[PhotoOutline],
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Comparison, CompareError> {
        compare(subject, photos, stopped)
    }
}
