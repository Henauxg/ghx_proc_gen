//! The events of the plugins that run generators.

use bevy::ecs::entity::Entity;
use bevy::ecs::event::EntityEvent;
use ghx_proc_gen::generator::model::ModelInstance;
use ghx_proc_gen::generator::GeneratedCell;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::grid_data::GridData;

/// The simple plugin filled the whole grid of a generator. The debug plugin sends
/// [`CellsGeneratedEvent`] instead, in every mode.
#[derive(EntityEvent, Clone, Debug)]
pub struct GridGeneratedEvent<C: CoordinateSystem> {
    /// The entity of the generator.
    pub entity: Entity,
    /// The model of each cell.
    pub grid_data: GridData<C, ModelInstance>,
}

/// The generator of this entity starts again, and only keeps the initial cells and the painted
/// ones.
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationResetEvent(pub Entity);

/// Some cells of a generator got their model.
#[derive(EntityEvent, Clone, Debug)]
pub struct CellsGeneratedEvent {
    /// The entity of the generator.
    pub entity: Entity,
    /// The cells, with their models.
    pub cells: Vec<GeneratedCell>,
}
