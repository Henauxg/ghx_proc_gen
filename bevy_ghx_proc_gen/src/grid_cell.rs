//! The entities of the cells, and systems that add components to them.

use bevy::ecs::bundle::Bundle;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::{Added, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res};
use bevy::platform::collections::HashSet;
use bevy::prelude::{Deref, DerefMut};
use ghx_proc_gen::generator::model::ModelIndex;
use ghx_proc_gen::ghx_grid::grid::CellIndex;

/// Marks an entity that was spawned for a cell of a grid. It contains the index of this cell.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridCell(pub CellIndex);

/// Marks a cell that the debug plugin shows for a moment, so that the user can point at it.
#[derive(Component, Clone, Copy, Debug)]
pub struct CursorTarget;

/// The models of a generator that have no assets, such as a model for empty cells.
///
/// The debug plugin can skip these models when it generates step by step.
#[derive(Component, Clone, Debug, Default, Deref, DerefMut, PartialEq, Eq)]
pub struct VoidCells(pub HashSet<ModelIndex>);

/// Adds the default value of a component or a bundle to each spawned cell.
///
/// ```
/// use bevy::prelude::*;
/// use bevy_ghx_proc_gen::insert_default_bundle_to_spawned_cells;
///
/// #[derive(Component, Default)]
/// struct IsVisited(bool);
///
/// App::new().add_systems(Update, insert_default_bundle_to_spawned_cells::<IsVisited>);
/// ```
pub fn insert_default_bundle_to_spawned_cells<B: Bundle + Default>(
    mut commands: Commands,
    spawned_cells: Query<Entity, (Added<GridCell>, Without<CursorTarget>)>,
) {
    for cell in spawned_cells.iter() {
        commands.entity(cell).try_insert(B::default());
    }
}

/// The component or the bundle that [`insert_bundle_from_resource_to_spawned_cells`] adds to the
/// cells.
// A component cannot be a resource too, because Bevy only keeps one entity with a resource.
#[derive(Resource, Clone, Debug, Default)]
pub struct CellBundleToClone<B: Bundle + Clone>(pub B);

/// Adds a copy of the bundle in [`CellBundleToClone`] to each spawned cell.
///
/// ```
/// use bevy::prelude::*;
/// use bevy_ghx_proc_gen::{insert_bundle_from_resource_to_spawned_cells, CellBundleToClone};
///
/// #[derive(Component, Clone)]
/// struct Animation {
///     seconds: f32,
/// }
///
/// App::new()
///     .insert_resource(CellBundleToClone(Animation { seconds: 0.8 }))
///     .add_systems(Update, insert_bundle_from_resource_to_spawned_cells::<Animation>);
/// ```
pub fn insert_bundle_from_resource_to_spawned_cells<B: Bundle + Clone>(
    mut commands: Commands,
    bundle_to_clone: Res<CellBundleToClone<B>>,
    spawned_cells: Query<Entity, (Added<GridCell>, Without<CursorTarget>)>,
) {
    for cell in spawned_cells.iter() {
        commands.entity(cell).try_insert(bundle_to_clone.0.clone());
    }
}
