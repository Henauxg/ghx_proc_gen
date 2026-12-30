//! The solver, which is an implementation of the AC-4 algorithm.
//!
//! A model supports another one if they can touch each other. The solver counts how many models
//! support each model on each cell, from each direction. When it removes a model from a cell, it
//! lowers the counts on the neighbours. A model without any support from one direction does not fit
//! any more, so the solver removes it too.

use std::sync::Arc;

use bitvec::slice::BitSlice;
use bitvec::vec::BitVec;
use crossbeam_channel::Sender;
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::direction::DirectionIndex;
use ghx_grid::grid::{CellIndex, Grid};
use ghx_grid::grid_data::GridData;
use ndarray::{Array, Ix3};
use rand::distributions::WeightedIndex;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
#[cfg(feature = "debug-traces")]
use tracing::{debug, info, trace};

use super::cell_heuristic::{CellSelectionHeuristic, CellSelector};
use super::generator::{GeneratedCell, GenerationStatus, ModelSelectionHeuristic, RngMode};
use super::model::{ModelInstance, ModelVariantIndex};
use super::observer::GenerationUpdate;
use super::rules::Rules;
use crate::{CellSetError, GeneratorError};

/// Where the solver writes the cells that get their model, if the caller wants them.
pub(super) type Collector<'cells> = Option<&'cells mut Vec<GeneratedCell>>;

/// A cell that must have a given model.
#[derive(Clone, Copy, Debug)]
pub(super) struct InitialCell {
    pub(super) cell_index: CellIndex,
    pub(super) model: ModelVariantIndex,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SolverStatus {
    Ongoing,
    Done,
    Failed(GeneratorError),
}

/// A model that was removed from a cell.
#[derive(Debug)]
struct Removal {
    cell_index: CellIndex,
    model: ModelVariantIndex,
}

#[derive(Debug)]
pub(super) struct Solver<C: CoordinateSystem, G: Grid<C>> {
    grid: G,
    rules: Arc<Rules<C>>,
    observers: Vec<Sender<GenerationUpdate>>,
    cell_selector: CellSelector,
    model_selection_heuristic: ModelSelectionHeuristic,

    status: SolverStatus,
    /// Whether `generate` already returned the current generation.
    is_returned: bool,
    seed: u64,
    rng: StdRng,
    cells_left: usize,
    /// The bit `cell_index * models_count + model` is set if `model` still fits on the cell.
    possible_models: BitVec<usize>,
    /// How many models still fit on each cell.
    possible_models_counts: Vec<usize>,
    /// The removals that the neighbours have not taken into account yet.
    removals: Vec<Removal>,
    /// The number of models that support a model on a cell, from a direction, at
    /// `(cell_index, model, direction)`. It is 0 once the model is removed, or if there is no
    /// neighbour.
    supports: Array<usize, Ix3>,
}

impl<C: CoordinateSystem, G: Grid<C>> Solver<C, G> {
    pub(super) fn new(
        rules: Arc<Rules<C>>,
        grid: G,
        cell_selection_heuristic: CellSelectionHeuristic,
        model_selection_heuristic: ModelSelectionHeuristic,
        rng_mode: RngMode,
        observers: Vec<Sender<GenerationUpdate>>,
    ) -> Self {
        let seed = match rng_mode {
            RngMode::Seeded(seed) => seed,
            RngMode::RandomSeed => rand::thread_rng().gen(),
        };
        let cells_count = grid.cell_count();
        let models_count = rules.models_count();
        Self {
            cell_selector: CellSelector::new(
                cell_selection_heuristic,
                rules.weights(),
                cells_count,
            ),
            model_selection_heuristic,
            observers,
            status: SolverStatus::Ongoing,
            is_returned: false,
            seed,
            rng: StdRng::seed_from_u64(seed),
            cells_left: cells_count,
            possible_models: BitVec::repeat(true, cells_count * models_count),
            possible_models_counts: vec![models_count; cells_count],
            removals: Vec::new(),
            supports: Array::zeros((cells_count, models_count, grid.directions_count())),
            grid,
            rules,
        }
    }

    pub(super) fn grid(&self) -> &G {
        &self.grid
    }

    pub(super) fn rules(&self) -> &Rules<C> {
        &self.rules
    }

    pub(super) fn status(&self) -> SolverStatus {
        self.status
    }

    pub(super) fn seed(&self) -> u64 {
        self.seed
    }

    pub(super) fn cells_left(&self) -> usize {
        self.cells_left
    }

    pub(super) fn add_observer(&mut self, observer: Sender<GenerationUpdate>) {
        self.observers.push(observer);
    }

    /// Returns the models that still fit on a cell, or none if the cell does not exist.
    pub(super) fn possible_models(
        &self,
        cell_index: CellIndex,
    ) -> impl Iterator<Item = ModelVariantIndex> + '_ {
        let models_count = self.rules.models_count();
        let start = cell_index.get().saturating_mul(models_count);
        let models = self
            .possible_models
            .get(start..start.saturating_add(models_count));
        let models = models.unwrap_or(BitSlice::empty()).iter_ones();
        models.map(ModelVariantIndex::new)
    }

    /// Returns the first model that still fits on a cell. Only a cell of a failed generation has
    /// none.
    fn first_possible_model(&self, cell_index: CellIndex) -> ModelVariantIndex {
        self.possible_models(cell_index)
            .next()
            .unwrap_or(ModelVariantIndex::new(0))
    }

    fn is_possible(&self, cell_index: CellIndex, model: ModelVariantIndex) -> bool {
        let bit = self
            .possible_models
            .get(cell_index.get() * self.rules.models_count() + model.get());
        bit.is_some_and(|bit| *bit)
    }

    /// Returns the model of each cell. A cell that has none yet gets the first one that fits.
    pub(super) fn to_grid_data(&self) -> GridData<C, ModelInstance, G> {
        GridData::from_fn(self.grid.clone(), |cell_index| {
            self.rules.instance(self.first_possible_model(cell_index))
        })
    }

    /// Starts the first generation.
    pub(super) fn start(
        &mut self,
        initial_cells: &[InitialCell],
        mut collector: Collector<'_>,
    ) -> Result<(), CellSetError> {
        self.initialize_supports(&mut collector)?;
        for &initial_cell in initial_cells {
            self.checked_set(initial_cell, &mut collector)?;
        }
        Ok(())
    }

    /// Starts again with the next seed.
    pub(super) fn reinitialize(
        &mut self,
        initial_cells: &[InitialCell],
        mut collector: Collector<'_>,
    ) -> GenerationStatus {
        self.reset(initial_cells, &mut collector)
            // `start` and `set_and_propagate` already accepted these cells, so they cannot fail
            // here. If they did, the status would be `Failed`, and the next step would return it.
            .unwrap_or(GenerationStatus::Ongoing)
    }

    fn reset(
        &mut self,
        initial_cells: &[InitialCell],
        collector: &mut Collector<'_>,
    ) -> Result<GenerationStatus, CellSetError> {
        self.seed = self.rng.gen();
        #[cfg(feature = "debug-traces")]
        info!(
            "Starting again with seed {}, status was {:?}",
            self.seed, self.status
        );

        self.rng = StdRng::seed_from_u64(self.seed);
        self.status = SolverStatus::Ongoing;
        self.is_returned = false;
        self.cells_left = self.grid.cell_count();
        self.possible_models.fill(true);
        self.possible_models_counts.fill(self.rules.models_count());
        self.removals.clear();
        self.cell_selector.reset(self.grid.cell_count());
        self.notify(GenerationUpdate::Reinitializing(self.seed));

        let mut status = self.initialize_supports(collector)?;
        for &initial_cell in initial_cells {
            status = self.checked_set(initial_cell, collector)?;
        }
        Ok(status)
    }

    /// Counts the supports of each model on each cell, and removes the models that have none.
    fn initialize_supports(
        &mut self,
        collector: &mut Collector<'_>,
    ) -> Result<GenerationStatus, GeneratorError> {
        #[cfg(feature = "debug-traces")]
        debug!("Counting the supports");

        if self.rules.models_count() == 1 {
            for cell_index in (0..self.grid.cell_count()).map(CellIndex::new) {
                self.mark_generated(cell_index, ModelVariantIndex::new(0), collector);
            }
        }
        let result = self
            .count_supports(collector)
            .and_then(|()| self.propagate(collector));
        self.end_step(result)
    }

    fn count_supports(&mut self, collector: &mut Collector<'_>) -> Result<(), GeneratorError> {
        let mut neighbours = vec![None; self.grid.directions_count()];
        for cell_index in (0..self.grid.cell_count()).map(CellIndex::new) {
            self.grid
                .neighbours_by_direction(cell_index, &mut neighbours);
            for model in (0..self.rules.models_count()).map(ModelVariantIndex::new) {
                self.count_model_supports(cell_index, model, &neighbours, collector)?;
            }
        }
        Ok(())
    }

    fn count_model_supports(
        &mut self,
        cell_index: CellIndex,
        model: ModelVariantIndex,
        neighbours: &[Option<CellIndex>],
        collector: &mut Collector<'_>,
    ) -> Result<(), GeneratorError> {
        use ghx_grid::direction::GridDirection;

        for &direction in self.grid.coord_system().directions() {
            // The models of the neighbour behind the cell support it from `direction`.
            let behind = direction.opposite().index();
            let has_neighbour = neighbours.get(behind.get()).is_some_and(Option::is_some);
            let supports = if has_neighbour {
                self.rules.allowed_models(model, behind).len()
            } else {
                0
            };
            *self.supports_mut(cell_index, model, direction.index()) = supports;
            if has_neighbour && supports == 0 {
                return self.remove_model(cell_index, model, collector);
            }
        }
        Ok(())
    }

    /// Generates the cells that are left. First starts again if the generation failed, or if this
    /// method already returned it. Starts again up to `max_retry_count` times after a failure.
    /// Returns the number of tries.
    pub(super) fn generate(
        &mut self,
        max_retry_count: u32,
        initial_cells: &[InitialCell],
    ) -> Result<u32, GeneratorError> {
        let mut try_count: u32 = 1;
        loop {
            #[cfg(feature = "debug-traces")]
            info!("Try n°{try_count}");

            let is_failed = matches!(self.status, SolverStatus::Failed(_));
            if is_failed || self.is_returned {
                self.reinitialize(initial_cells, None);
            }
            match self.generate_cells_left() {
                Ok(()) => {
                    self.is_returned = true;
                    return Ok(try_count);
                }
                Err(error) if try_count > max_retry_count => return Err(error),
                Err(_) => try_count = try_count.saturating_add(1),
            }
        }
    }

    fn generate_cells_left(&mut self) -> Result<(), GeneratorError> {
        while self.select_and_propagate(None)? == GenerationStatus::Ongoing {}
        Ok(())
    }

    pub(super) fn set_and_propagate(
        &mut self,
        request: InitialCell,
        mut collector: Collector<'_>,
    ) -> Result<GenerationStatus, CellSetError> {
        if let SolverStatus::Failed(error) = self.status {
            return Err(error.into());
        }
        self.checked_set(request, &mut collector)
    }

    /// Gives a model to a cell. Does nothing if the cell already has this model.
    fn checked_set(
        &mut self,
        InitialCell { cell_index, model }: InitialCell,
        collector: &mut Collector<'_>,
    ) -> Result<GenerationStatus, CellSetError> {
        if model.get() >= self.rules.models_count() {
            return Err(CellSetError::InvalidModelIndex(model));
        }
        let Some(&possible_models_count) = self.possible_models_counts.get(cell_index.get()) else {
            return Err(CellSetError::InvalidCellIndex(cell_index));
        };
        if !self.is_possible(cell_index, model) {
            return Err(CellSetError::IllegalModel { model, cell_index });
        }
        if possible_models_count == 1 {
            return Ok(self.update_status());
        }
        Ok(self.select(cell_index, model, collector)?)
    }

    pub(super) fn select_and_propagate(
        &mut self,
        mut collector: Collector<'_>,
    ) -> Result<GenerationStatus, GeneratorError> {
        match self.status {
            SolverStatus::Ongoing => {}
            SolverStatus::Done => return Ok(GenerationStatus::Done),
            SolverStatus::Failed(error) => return Err(error),
        }
        let Some(cell_index) = self
            .cell_selector
            .select(&self.possible_models_counts, &mut self.rng)
        else {
            self.status = SolverStatus::Done;
            return Ok(GenerationStatus::Done);
        };
        match self.choose_model(cell_index) {
            Some(model) => self.select(cell_index, model, &mut collector),
            None => self.end_step(Err(GeneratorError { cell_index })),
        }
    }

    /// Chooses one of the models that still fit on a cell.
    fn choose_model(&mut self, cell_index: CellIndex) -> Option<ModelVariantIndex> {
        use rand::distributions::Distribution;

        match self.model_selection_heuristic {
            ModelSelectionHeuristic::WeightedProbability => {
                let models: Vec<ModelVariantIndex> = self.possible_models(cell_index).collect();
                let weights = models.iter().filter_map(|&model| self.rules.weight(model));
                let distribution = WeightedIndex::new(weights).ok()?;
                models.get(distribution.sample(&mut self.rng)).copied()
            }
        }
    }

    /// Gives a model to a cell that has none, and removes the models that do not fit any more on
    /// the other cells.
    fn select(
        &mut self,
        cell_index: CellIndex,
        model: ModelVariantIndex,
        collector: &mut Collector<'_>,
    ) -> Result<GenerationStatus, GeneratorError> {
        #[cfg(feature = "debug-traces")]
        debug!(
            "Give the model {:?} named '{}' to the cell {cell_index} at position {:?}",
            self.rules.instance(model),
            self.rules.name_or_default(model),
            self.grid.pos_from_index(cell_index)
        );

        self.mark_generated(cell_index, model, collector);
        self.remove_other_models(cell_index, model);
        let result = self.propagate(collector);
        self.end_step(result)
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "there is a count for each cell of the grid"
    )]
    fn remove_other_models(&mut self, cell_index: CellIndex, selected: ModelVariantIndex) {
        let models_count = self.rules.models_count();
        for model in (0..models_count).map(ModelVariantIndex::new) {
            if model != selected && self.is_possible(cell_index, model) {
                self.clear_supports(cell_index, model);
                self.possible_models
                    .set(cell_index.get() * models_count + model.get(), false);
                self.removals.push(Removal { cell_index, model });
            }
        }
        self.possible_models_counts[cell_index.get()] = 1;
        self.cell_selector.close_cell(cell_index);
    }

    /// Removes a model that still fits on a cell.
    #[expect(
        clippy::indexing_slicing,
        reason = "there is a count for each cell of the grid"
    )]
    fn remove_model(
        &mut self,
        cell_index: CellIndex,
        model: ModelVariantIndex,
        collector: &mut Collector<'_>,
    ) -> Result<(), GeneratorError> {
        self.clear_supports(cell_index, model);
        self.possible_models.set(
            cell_index.get() * self.rules.models_count() + model.get(),
            false,
        );
        self.cell_selector.remove_model(cell_index, model);
        let models_left = &mut self.possible_models_counts[cell_index.get()];
        *models_left -= 1;
        let models_left = *models_left;

        #[cfg(feature = "debug-traces")]
        trace!(
            "Remove the model {:?} named '{}' from the cell {cell_index} at position {:?}, {} models left",
            self.rules.instance(model),
            self.rules.name_or_default(model),
            self.grid.pos_from_index(cell_index),
            models_left
        );

        if models_left == 0 {
            return Err(GeneratorError { cell_index });
        }
        if models_left == 1 {
            let forced_model = self.first_possible_model(cell_index);
            #[cfg(feature = "debug-traces")]
            debug!(
                "Only the model {:?} named '{}' still fits on the cell {cell_index} at position {:?}",
                self.rules.instance(forced_model),
                self.rules.name_or_default(forced_model),
                self.grid.pos_from_index(cell_index)
            );
            self.mark_generated(cell_index, forced_model, collector);
        }
        self.removals.push(Removal { cell_index, model });
        Ok(())
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "the solver only uses the cells and directions of its grid, and the models of its rules"
    )]
    fn supports_mut(
        &mut self,
        cell_index: CellIndex,
        model: ModelVariantIndex,
        direction: DirectionIndex,
    ) -> &mut usize {
        &mut self.supports[(cell_index.get(), model.get(), direction.get())]
    }

    fn clear_supports(&mut self, cell_index: CellIndex, model: ModelVariantIndex) {
        for direction in (0..self.grid.directions_count()).map(DirectionIndex::new) {
            *self.supports_mut(cell_index, model, direction) = 0;
        }
    }

    /// Lowers the supports on the neighbours of each removal, and removes the models that have no
    /// support left, until nothing changes any more.
    fn propagate(&mut self, collector: &mut Collector<'_>) -> Result<(), GeneratorError> {
        // Another reference to the rules, so that `self` can change in the loop.
        let rules = Arc::clone(&self.rules);
        let mut neighbours = vec![None; self.grid.directions_count()];
        while let Some(removal) = self.removals.pop() {
            self.grid
                .neighbours_by_direction(removal.cell_index, &mut neighbours);
            for (direction, &neighbour) in neighbours.iter().enumerate() {
                let Some(neighbour) = neighbour else {
                    continue;
                };
                let direction = DirectionIndex::new(direction);
                for &model in rules.allowed_models(removal.model, direction) {
                    let supports = self.supports_mut(neighbour, model, direction);
                    // It is already 0 if the model was removed.
                    if *supports > 0 {
                        *supports -= 1;
                        if *supports == 0 {
                            self.remove_model(neighbour, model, collector)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Updates the status after a step, and tells the observers if the step failed.
    fn end_step(
        &mut self,
        result: Result<(), GeneratorError>,
    ) -> Result<GenerationStatus, GeneratorError> {
        if let Err(error) = result {
            #[cfg(feature = "debug-traces")]
            debug!("The generation failed: {error}");

            self.status = SolverStatus::Failed(error);
            self.notify(GenerationUpdate::Failed(error.cell_index));
            return Err(error);
        }
        Ok(self.update_status())
    }

    fn update_status(&mut self) -> GenerationStatus {
        if self.cells_left == 0 {
            self.status = SolverStatus::Done;
            GenerationStatus::Done
        } else {
            self.status = SolverStatus::Ongoing;
            GenerationStatus::Ongoing
        }
    }

    /// Records that a cell got its model, and tells the observers and the collector.
    fn mark_generated(
        &mut self,
        cell_index: CellIndex,
        model: ModelVariantIndex,
        collector: &mut Collector<'_>,
    ) {
        self.cells_left = self.cells_left.saturating_sub(1);
        let cell = GeneratedCell {
            cell_index,
            model_instance: self.rules.instance(model),
        };
        self.notify(GenerationUpdate::Generated(cell));
        if let Some(collector) = collector {
            collector.push(cell);
        }
    }

    fn notify(&self, update: GenerationUpdate) {
        for observer in &self.observers {
            // It only fails if the observer was dropped.
            let _ = observer.send(update);
        }
    }
}
