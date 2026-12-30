//! The builder of a [`Generator`].

use std::sync::Arc;

use crossbeam_channel::Sender;
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::grid::{CellIndex, CellRef, Grid};
use ghx_grid::grid_data::GridData;

use super::cell_heuristic::CellSelectionHeuristic;
use super::model::ModelVariantIndex;
use super::observer::{GenerationUpdate, QueuedObserver, QueuedStatefulObserver};
use super::rules::{ModelVariantRef, Rules};
use super::solver::{Collector, InitialCell};
use super::{GeneratedCell, Generator, ModelSelectionHeuristic, RngMode};
use crate::{CellSetError, GeneratorBuilderError};

/// How many times a generation starts again after a failure, by default.
pub const DEFAULT_RETRY_COUNT: u32 = 50;

/// The type of the rules or of the grid of a [`GeneratorBuilder`] that has none yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unset;

/// Creates a [`Generator`].
///
/// It needs [`Rules`], then a grid that uses the same coordinate system. The rest is optional.
///
/// ```
/// use ghx_proc_gen::generator::builder::GeneratorBuilder;
/// use ghx_proc_gen::generator::model::ModelCollection;
/// use ghx_proc_gen::generator::rules::RulesBuilder;
/// use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
/// use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
///
/// let mut sockets = SocketCollection::new();
/// let grass = sockets.create();
/// sockets.add_connection(grass, [grass]);
/// let mut models = ModelCollection::new();
/// models.create(SocketsCartesian2D::Mono(grass));
/// let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;
///
/// let generator = GeneratorBuilder::new()
///     .with_rules(rules)
///     .with_grid(RegularGrid::new_cartesian_2d(10, 10))
///     .build()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct GeneratorBuilder<R, G> {
    rules: R,
    grid: G,
    settings: GeneratorSettings,
}

/// The settings that do not depend on the coordinate system.
#[derive(Clone, Debug)]
pub(super) struct GeneratorSettings {
    pub(super) max_retry_count: u32,
    pub(super) cell_selection_heuristic: CellSelectionHeuristic,
    pub(super) model_selection_heuristic: ModelSelectionHeuristic,
    pub(super) rng_mode: RngMode,
    pub(super) observers: Vec<Sender<GenerationUpdate>>,
    pub(super) initial_cells: Vec<InitialCell>,
}

impl GeneratorBuilder<Unset, Unset> {
    /// Creates a builder with the default settings.
    #[must_use]
    pub fn new() -> Self {
        Self {
            rules: Unset,
            grid: Unset,
            settings: GeneratorSettings {
                max_retry_count: DEFAULT_RETRY_COUNT,
                cell_selection_heuristic: CellSelectionHeuristic::default(),
                model_selection_heuristic: ModelSelectionHeuristic::WeightedProbability,
                rng_mode: RngMode::RandomSeed,
                observers: Vec::new(),
                initial_cells: Vec::new(),
            },
        }
    }

    /// Sets the rules.
    #[must_use]
    pub fn with_rules<C: CoordinateSystem>(
        self,
        rules: Rules<C>,
    ) -> GeneratorBuilder<Arc<Rules<C>>, Unset> {
        self.with_shared_rules(Arc::new(rules))
    }

    /// Sets the rules. Several generators can share them.
    #[must_use]
    pub fn with_shared_rules<C: CoordinateSystem>(
        self,
        rules: Arc<Rules<C>>,
    ) -> GeneratorBuilder<Arc<Rules<C>>, Unset> {
        GeneratorBuilder {
            rules,
            grid: self.grid,
            settings: self.settings,
        }
    }
}

impl Default for GeneratorBuilder<Unset, Unset> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: CoordinateSystem> GeneratorBuilder<Arc<Rules<C>>, Unset> {
    /// Sets the grid.
    #[must_use]
    pub fn with_grid<G: Grid<C>>(self, grid: G) -> GeneratorBuilder<Arc<Rules<C>>, G> {
        GeneratorBuilder {
            rules: self.rules,
            grid,
            settings: self.settings,
        }
    }
}

impl<R, G> GeneratorBuilder<R, G> {
    /// Sets how many times a generation starts again after a failure. By default, it is
    /// [`DEFAULT_RETRY_COUNT`].
    #[must_use]
    pub fn with_max_retry_count(mut self, max_retry_count: u32) -> Self {
        self.settings.max_retry_count = max_retry_count;
        self
    }

    /// Sets how the generator chooses the next cell. By default, it is
    /// [`CellSelectionHeuristic::MinimumRemainingValue`].
    #[must_use]
    pub fn with_cell_heuristic(mut self, heuristic: CellSelectionHeuristic) -> Self {
        self.settings.cell_selection_heuristic = heuristic;
        self
    }

    /// Sets how the generator chooses the model of a cell. By default, it is
    /// [`ModelSelectionHeuristic::WeightedProbability`].
    #[must_use]
    pub fn with_model_heuristic(mut self, heuristic: ModelSelectionHeuristic) -> Self {
        self.settings.model_selection_heuristic = heuristic;
        self
    }

    /// Sets how the generator gets its seed. By default, it is [`RngMode::RandomSeed`].
    #[must_use]
    pub fn with_rng(mut self, rng_mode: RngMode) -> Self {
        self.settings.rng_mode = rng_mode;
        self
    }

    /// Gives models to cells, at the start of each generation.
    ///
    /// [`with_initial_cells`](GeneratorBuilder::with_initial_cells) accepts more types than
    /// indexes.
    #[must_use]
    pub fn with_initial_cells_raw(
        mut self,
        initial_cells: impl IntoIterator<Item = (CellIndex, ModelVariantIndex)>,
    ) -> Self {
        let initial_cells = initial_cells.into_iter();
        self.settings
            .initial_cells
            .extend(initial_cells.map(|(cell_index, model)| InitialCell { cell_index, model }));
        self
    }
}

impl<C: CoordinateSystem, G: Grid<C>> GeneratorBuilder<Arc<Rules<C>>, G> {
    /// Adds an observer to the generator, and returns it.
    ///
    /// It also sees the cells that get their model when the generator is built.
    #[must_use]
    pub fn add_queued_stateful_observer(&mut self) -> QueuedStatefulObserver<C, G> {
        let (sender, receiver) = crossbeam_channel::unbounded();
        self.settings.observers.push(sender);
        QueuedStatefulObserver::from_receiver(receiver, self.grid.clone())
    }

    /// Adds an observer to the generator, and returns it.
    ///
    /// It also sees the cells that get their model when the generator is built.
    #[must_use]
    pub fn add_queued_observer(&mut self) -> QueuedObserver {
        let (sender, receiver) = crossbeam_channel::unbounded();
        self.settings.observers.push(sender);
        QueuedObserver::from_receiver(receiver)
    }

    /// Gives models to cells, at the start of each generation.
    ///
    /// # Errors
    ///
    /// Returns an error if a position is outside the grid, or if the rules do not have one of the
    /// models.
    pub fn with_initial_cells<N: CellRef<C, G>, M: ModelVariantRef<C>>(
        mut self,
        initial_cells: impl IntoIterator<Item = (N, M)>,
    ) -> Result<Self, GeneratorBuilderError> {
        for (cell, model) in initial_cells {
            let model = model.to_index(&self.rules)?;
            let cell_index = cell.to_index(&self.grid).ok_or(CellSetError::OutsideGrid)?;
            self.settings
                .initial_cells
                .push(InitialCell { cell_index, model });
        }
        Ok(self)
    }

    /// Gives the models of `data` to the cells, at the start of each generation. A cell with `None`
    /// has no initial model.
    ///
    /// # Errors
    ///
    /// Returns an error if `data` does not have the size of the grid of the generator, or if the
    /// rules do not have one of the models.
    pub fn with_initial_grid<M: ModelVariantRef<C>>(
        mut self,
        data: GridData<C, Option<M>, G>,
    ) -> Result<Self, GeneratorBuilderError> {
        let (initial, expected) = (data.grid().cell_count(), self.grid.cell_count());
        if initial != expected {
            return Err(GeneratorBuilderError::InvalidGridSize { initial, expected });
        }
        // A 2x4 grid has as many cells as a 4x2 grid, but an index is another position in it.
        let has_same_position = |index| {
            let pos = self.grid.pos_from_index(index);
            pos.and_then(|pos| data.grid().index_from_pos(pos)) == Some(index)
        };
        if !data.indexes().all(has_same_position) {
            return Err(GeneratorBuilderError::InvalidGridShape);
        }
        for (cell_index, model) in data.iter_with_index() {
            if let Some(model) = model {
                let model = model.to_index(&self.rules)?;
                self.settings
                    .initial_cells
                    .push(InitialCell { cell_index, model });
            }
        }
        Ok(self)
    }

    /// Creates the generator, and gives the initial cells their models.
    ///
    /// # Errors
    ///
    /// Returns an error if an initial cell does not exist, if its model does not fit on it, or if
    /// the rules allow no model on a cell of the grid.
    pub fn build(self) -> Result<Generator<C, G>, GeneratorBuilderError> {
        Ok(self.build_with(None)?)
    }

    /// Does the same as [`build`](Self::build), and also returns the cells that got their model.
    ///
    /// # Errors
    ///
    /// Returns an error if an initial cell does not exist, if its model does not fit on it, or if
    /// the rules allow no model on a cell of the grid.
    pub fn build_collected(
        self,
    ) -> Result<(Generator<C, G>, Vec<GeneratedCell>), GeneratorBuilderError> {
        let mut generated = Vec::new();
        let generator = self.build_with(Some(&mut generated))?;
        Ok((generator, generated))
    }

    fn build_with(self, collector: Collector<'_>) -> Result<Generator<C, G>, CellSetError> {
        Generator::try_new(self.rules, self.grid, self.settings, collector)
    }
}
