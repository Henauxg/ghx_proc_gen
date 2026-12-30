//! The public side of the generator.

use std::fmt;
use std::sync::Arc;

#[cfg(feature = "bevy")]
use bevy::ecs::component::Component;
use crossbeam_channel::Receiver;
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::grid::{CellIndex, CellRef, Grid};
use ghx_grid::grid_data::GridData;
use ghx_grid::regular_grid::RegularGrid;
use ghx_grid::rotation::GridRotation;

use super::builder::GeneratorSettings;
use super::model::{ModelIndex, ModelInstance};
use super::observer::GenerationUpdate;
use super::rotation;
use super::rules::{ModelInfo, ModelVariantRef, Rules};
use super::solver::{Collector, InitialCell, Solver, SolverStatus};
use crate::{CellSetError, GeneratorError};

/// How the generator chooses a model for a cell, among the models that still fit on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelSelectionHeuristic {
    /// Chooses a random model. A model with a larger weight is chosen more often.
    #[default]
    WeightedProbability,
}

/// How the generator gets the seed of its random numbers.
///
/// Each time a generator starts again, it uses its random numbers to create the next seed. If a
/// generation with the seed `s1` fails twice and then succeeds with the seed `s3`, a generation
/// that starts with `s2` or `s3` gives the same result. It needs fewer tries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RngMode {
    /// Starts with this seed.
    ///
    /// Another version of this crate can give another result for the same seed. To keep a result,
    /// save the generated grid.
    Seeded(u64),
    /// Starts with a random seed. [`Generator::seed`] returns it.
    #[default]
    RandomSeed,
}

/// The state of a generation that has not failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GenerationStatus {
    /// Some cells have no model yet.
    #[default]
    Ongoing,
    /// Every cell has a model.
    Done,
}

/// How long a cell keeps the model that [`Generator::set_and_propagate`] gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Persistence {
    /// Until the generator starts again.
    CurrentGeneration,
    /// In the current generation and in each next one, like an
    /// [initial cell](super::builder::GeneratorBuilder::with_initial_cells).
    EveryGeneration,
}

/// A cell with the model that the generator chose for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GeneratedCell {
    /// The index of the cell in the grid.
    pub cell_index: CellIndex,
    /// The model.
    pub model_instance: ModelInstance,
}

/// How a generation went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GenerationInfo {
    /// The number of tries, including the one that succeeded.
    pub try_count: u32,
}

/// Fills a grid with models that follow [`Rules`].
///
/// Create it with a [`GeneratorBuilder`](super::builder::GeneratorBuilder). Then generate the whole
/// grid at once with [`generate_grid`](Self::generate_grid), or cell by cell with
/// [`select_and_propagate`](Self::select_and_propagate).
///
/// After each choice, the generator removes the models that do not fit any more on the other cells.
/// If only one model still fits on a cell, the cell gets this model. If no model fits on a cell,
/// the generation fails.
///
/// The type of the grid is [`RegularGrid`] if you leave it out.
#[derive(Debug)]
#[cfg_attr(feature = "bevy", derive(Component))]
pub struct Generator<C: CoordinateSystem, G: Grid<C> = RegularGrid<C>> {
    max_retry_count: u32,
    initial_cells: Vec<InitialCell>,
    solver: Solver<C, G>,
}

impl<C: CoordinateSystem, G: Grid<C>> Generator<C, G> {
    pub(super) fn try_new(
        rules: Arc<Rules<C>>,
        grid: G,
        settings: GeneratorSettings,
        collector: Collector<'_>,
    ) -> Result<Self, CellSetError> {
        let mut solver = Solver::new(
            rules,
            grid,
            settings.cell_selection_heuristic,
            settings.model_selection_heuristic,
            settings.rng_mode,
            settings.observers,
        );
        solver.start(&settings.initial_cells, collector)?;
        Ok(Self {
            max_retry_count: settings.max_retry_count,
            initial_cells: settings.initial_cells,
            solver,
        })
    }

    /// Returns how many times [`generate`](Self::generate) starts again after a failure.
    #[must_use]
    pub fn max_retry_count(&self) -> u32 {
        self.max_retry_count
    }

    /// Sets how many times [`generate`](Self::generate) starts again after a failure.
    pub fn set_max_retry_count(&mut self, max_retry_count: u32) {
        self.max_retry_count = max_retry_count;
    }

    /// Returns the seed of the current generation. See [`RngMode`].
    #[must_use]
    pub fn seed(&self) -> u64 {
        self.solver.seed()
    }

    /// Returns the grid.
    #[must_use]
    pub fn grid(&self) -> &G {
        self.solver.grid()
    }

    /// Returns the rules.
    #[must_use]
    pub fn rules(&self) -> &Rules<C> {
        self.solver.rules()
    }

    /// Returns how many cells have no model yet.
    #[must_use]
    pub fn cells_left(&self) -> usize {
        self.solver.cells_left()
    }

    /// Returns the model of each cell, or `None` if the generation is not done.
    #[must_use]
    pub fn to_grid_data(&self) -> Option<GridData<C, ModelInstance, G>> {
        match self.solver.status() {
            SolverStatus::Ongoing | SolverStatus::Failed(_) => None,
            SolverStatus::Done => Some(self.solver.to_grid_data()),
        }
    }

    /// Does the same as [`generate`](Self::generate), and also returns the model of each cell.
    ///
    /// # Errors
    ///
    /// Returns the error of the last try if every try fails.
    pub fn generate_grid(
        &mut self,
    ) -> Result<(GenerationInfo, GridData<C, ModelInstance, G>), GeneratorError> {
        let info = self.generate()?;
        Ok((info, self.solver.to_grid_data()))
    }

    /// Generates every cell that has no model yet.
    ///
    /// If the generation fails, it starts again with the next seed, up to
    /// [`max_retry_count`](Self::max_retry_count) times.
    ///
    /// If the previous generation failed, or if this method already generated it, this method first
    /// starts again with the next seed. It keeps a generation that was completed in another way,
    /// for example by the initial cells or by [`set_and_propagate`](Self::set_and_propagate).
    ///
    /// # Errors
    ///
    /// Returns the error of the last try if every try fails.
    pub fn generate(&mut self) -> Result<GenerationInfo, GeneratorError> {
        let try_count = self
            .solver
            .generate(self.max_retry_count, &self.initial_cells)?;
        Ok(GenerationInfo { try_count })
    }

    /// Chooses a cell and its model, and removes the models that do not fit any more on the other
    /// cells. More than one cell can get its model.
    ///
    /// Does nothing if the generation is already done.
    ///
    /// # Errors
    ///
    /// Returns an error if the generation fails, or if it had already failed.
    pub fn select_and_propagate(&mut self) -> Result<GenerationStatus, GeneratorError> {
        self.solver.select_and_propagate(None)
    }

    /// Does the same as [`select_and_propagate`](Self::select_and_propagate), and also returns the
    /// cells that got their model.
    ///
    /// # Errors
    ///
    /// Returns an error if the generation fails, or if it had already failed.
    pub fn select_and_propagate_collected(
        &mut self,
    ) -> Result<(GenerationStatus, Vec<GeneratedCell>), GeneratorError> {
        let mut generated = Vec::new();
        let status = self.solver.select_and_propagate(Some(&mut generated))?;
        Ok((status, generated))
    }

    /// Gives a model to a cell, and removes the models that do not fit any more on the other cells.
    /// More than one cell can get its model.
    ///
    /// If the cell already has this model, nothing changes. Once the generation is done, each cell
    /// only accepts the model that it has. To choose another one, first call
    /// [`reinitialize`](Self::reinitialize).
    ///
    /// # Errors
    ///
    /// Returns an error if the cell or the model does not exist, if the model does not fit on the
    /// cell, if the generation fails, or if it had already failed.
    pub fn set_and_propagate<N: CellRef<C, G>, M: ModelVariantRef<C>>(
        &mut self,
        cell: N,
        model: M,
        persistence: Persistence,
    ) -> Result<GenerationStatus, CellSetError> {
        self.set(cell, model, persistence, None)
    }

    /// Does the same as [`set_and_propagate`](Self::set_and_propagate), and also returns the cells
    /// that got their model, including `cell`.
    ///
    /// # Errors
    ///
    /// Returns an error if the cell or the model does not exist, if the model does not fit on the
    /// cell, if the generation fails, or if it had already failed.
    pub fn set_and_propagate_collected<N: CellRef<C, G>, M: ModelVariantRef<C>>(
        &mut self,
        cell: N,
        model: M,
        persistence: Persistence,
    ) -> Result<(GenerationStatus, Vec<GeneratedCell>), CellSetError> {
        let mut generated = Vec::new();
        let status = self.set(cell, model, persistence, Some(&mut generated))?;
        Ok((status, generated))
    }

    fn set<N: CellRef<C, G>, M: ModelVariantRef<C>>(
        &mut self,
        cell: N,
        model: M,
        persistence: Persistence,
        collector: Collector<'_>,
    ) -> Result<GenerationStatus, CellSetError> {
        let request = InitialCell {
            cell_index: cell
                .to_index(self.solver.grid())
                .ok_or(CellSetError::OutsideGrid)?,
            model: model.to_index(self.solver.rules())?,
        };
        // An error here keeps the request out of the next generations, where it could contradict
        // the other initial cells.
        let status = self.solver.set_and_propagate(request, collector)?;
        if persistence == Persistence::EveryGeneration {
            self.initial_cells.push(request);
        }
        Ok(status)
    }

    /// Starts again with the next seed. The initial cells get their models again.
    pub fn reinitialize(&mut self) -> GenerationStatus {
        self.solver.reinitialize(&self.initial_cells, None)
    }

    /// Does the same as [`reinitialize`](Self::reinitialize), and also returns the cells that got
    /// their model.
    #[must_use = "call `reinitialize` if you do not need the cells"]
    pub fn reinitialize_collected(&mut self) -> (GenerationStatus, Vec<GeneratedCell>) {
        let mut generated = Vec::new();
        let status = self
            .solver
            .reinitialize(&self.initial_cells, Some(&mut generated));
        (status, generated)
    }

    /// Returns the models that still fit on a cell. There are none if the cell does not exist.
    pub fn models_on(&self, cell_index: CellIndex) -> impl Iterator<Item = ModelInstance> + '_ {
        self.solver
            .possible_models(cell_index)
            .map(|model| self.rules().instance(model))
    }

    /// Returns the models that still fit on a cell, with the rotations of a model grouped together.
    /// There are none if the cell does not exist.
    #[must_use]
    pub fn model_variations_on(&self, cell_index: CellIndex) -> Vec<ModelVariations> {
        let mut variations: Vec<ModelVariations> = Vec::new();
        for variant in self.solver.possible_models(cell_index) {
            let model = self.rules().instance(variant);
            // The rules keep the rotations of a model next to each other.
            match variations.last_mut() {
                Some(last) if last.index == model.model_index => {
                    last.rotations.push(model.rotation);
                }
                _ => variations.push(ModelVariations {
                    index: model.model_index,
                    info: self.rules().model_info(variant),
                    rotations: vec![model.rotation],
                }),
            }
        }
        variations
    }

    pub(super) fn create_observer_queue(&mut self) -> Receiver<GenerationUpdate> {
        // The queue has no limit, because a generation that starts again sends more updates than
        // there are cells.
        let (sender, receiver) = crossbeam_channel::unbounded();
        self.solver.add_observer(sender);
        receiver
    }
}

/// A model, with some of its rotations.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ModelVariations {
    /// The index of the model.
    pub index: ModelIndex,
    /// The weight and the name of the model.
    pub info: ModelInfo,
    /// The rotations.
    pub rotations: Vec<GridRotation>,
}

impl fmt::Display for ModelVariations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "id: {}, {}, ", self.index, self.info)?;
        // The default font of Bevy, in which the debug plugin shows this text, has no degree sign.
        let rotations: Vec<String> = self
            .rotations
            .iter()
            .map(|&rotation| rotation::degrees(rotation).to_string())
            .collect();
        let label = if rotations.len() == 1 {
            "rotation"
        } else {
            "rotations"
        };
        write!(f, "{label}: {}", rotations.join(", "))
    }
}
