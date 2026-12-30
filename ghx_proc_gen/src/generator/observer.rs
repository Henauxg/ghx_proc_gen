//! Observers, which receive what a generator does. They can be used in another thread than the
//! generator.

#[cfg(feature = "bevy")]
use bevy::ecs::component::Component;
use crossbeam_channel::Receiver;
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::grid::{CellIndex, Grid};
use ghx_grid::grid_data::GridData;
use ghx_grid::regular_grid::RegularGrid;

use super::model::ModelInstance;
use super::{GeneratedCell, Generator};

/// What a [`Generator`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationUpdate {
    /// A cell got its model.
    Generated(GeneratedCell),
    /// The generation starts again with this seed, and every cell loses its model.
    Reinitializing(u64),
    /// The generation failed, because no model fits on the cell with this index.
    Failed(CellIndex),
}

/// An observer that keeps the current model of each cell.
///
/// The models only change when a method reads the updates that the generator sent.
///
/// The type of the grid is [`RegularGrid`] if you leave it out.
#[derive(Debug)]
#[cfg_attr(feature = "bevy", derive(Component))]
pub struct QueuedStatefulObserver<C: CoordinateSystem, G: Grid<C> = RegularGrid<C>> {
    grid_data: GridData<C, Option<ModelInstance>, G>,
    receiver: Receiver<GenerationUpdate>,
}

impl<C: CoordinateSystem, G: Grid<C>> QueuedStatefulObserver<C, G> {
    /// Creates an observer of `generator`.
    ///
    /// It does not see the cells that got their model when the generator was built. Use
    /// [`add_queued_stateful_observer`](super::builder::GeneratorBuilder::add_queued_stateful_observer)
    /// to see them.
    #[must_use]
    pub fn new(generator: &mut Generator<C, G>) -> Self {
        let receiver = generator.create_observer_queue();
        Self::from_receiver(receiver, generator.grid().clone())
    }

    pub(super) fn from_receiver(receiver: Receiver<GenerationUpdate>, grid: G) -> Self {
        Self {
            grid_data: GridData::from_fn(grid, |_| None),
            receiver,
        }
    }

    /// Returns the model of each cell, or `None` for a cell that has none yet.
    #[must_use]
    pub fn grid_data(&self) -> &GridData<C, Option<ModelInstance>, G> {
        &self.grid_data
    }

    /// Reads every update that the generator sent.
    pub fn dequeue_all(&mut self) {
        while self.dequeue_one().is_some() {}
    }

    /// Reads the next update that the generator sent, and returns it if there is one.
    pub fn dequeue_one(&mut self) -> Option<GenerationUpdate> {
        let update = self.receiver.try_recv().ok()?;
        match update {
            GenerationUpdate::Generated(cell) => {
                if let Some(model) = self.grid_data.get_mut(cell.cell_index) {
                    *model = Some(cell.model_instance);
                }
            }
            GenerationUpdate::Reinitializing(_) | GenerationUpdate::Failed(_) => {
                self.grid_data.fill(None);
            }
        }
        Some(update)
    }
}

/// An observer that only returns the updates.
#[derive(Debug)]
#[cfg_attr(feature = "bevy", derive(Component))]
pub struct QueuedObserver {
    receiver: Receiver<GenerationUpdate>,
}

impl QueuedObserver {
    /// Creates an observer of `generator`.
    ///
    /// It does not see the cells that got their model when the generator was built. Use
    /// [`add_queued_observer`](super::builder::GeneratorBuilder::add_queued_observer) to see them.
    #[must_use]
    pub fn new<C: CoordinateSystem, G: Grid<C>>(generator: &mut Generator<C, G>) -> Self {
        Self::from_receiver(generator.create_observer_queue())
    }

    pub(super) fn from_receiver(receiver: Receiver<GenerationUpdate>) -> Self {
        Self { receiver }
    }

    /// Returns every update that the generator sent since the last call.
    #[must_use]
    pub fn dequeue_all(&mut self) -> Vec<GenerationUpdate> {
        self.receiver.try_iter().collect()
    }

    /// Returns the next update that the generator sent, if there is one.
    #[must_use]
    pub fn dequeue_one(&mut self) -> Option<GenerationUpdate> {
        self.receiver.try_recv().ok()
    }
}
