//! Plugins that generate each grid at once.

use std::marker::PhantomData;

use bevy::app::{App, Plugin, PluginGroup, PluginGroupBuilder, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::Added;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, ResMut};
#[cfg(feature = "log")]
use bevy::log::{info, warn};
use bevy::platform::collections::HashSet;
use ghx_proc_gen::generator::Generator;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

use crate::assets::BundleInserter;
use crate::events::GridGeneratedEvent;
use crate::spawner_plugin::ProcGenSpawnerPlugin;

/// Runs each new [`Generator`] component, and sends a [`GridGeneratedEvent`] when it succeeds.
///
/// If a generator fails after its last retry, the plugin runs it again in the next frame.
#[derive(Default, Clone, Copy, Debug)]
pub struct ProcGenSimpleRunnerPlugin<C: CoordinateSystem> {
    typestate: PhantomData<C>,
}

impl<C: CoordinateSystem> Plugin for ProcGenSimpleRunnerPlugin<C> {
    fn build(&self, app: &mut App) {
        use bevy::ecs::schedule::IntoScheduleConfigs;

        app.init_resource::<PendingGenerations>().add_systems(
            Update,
            (register_new_generations::<C>, generate_and_spawn::<C>).chain(),
        );
    }
}

impl<C: CoordinateSystem> ProcGenSimpleRunnerPlugin<C> {
    /// Creates the plugin.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Runs the generators and spawns their cells: a [`ProcGenSimpleRunnerPlugin`] and a
/// [`ProcGenSpawnerPlugin`].
#[derive(Default, Clone, Copy, Debug)]
pub struct ProcGenSimplePlugins<C: CoordinateSystem, A: BundleInserter> {
    typestate: PhantomData<(C, A)>,
}

impl<C: CoordinateSystem, A: BundleInserter> PluginGroup for ProcGenSimplePlugins<C, A> {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ProcGenSimpleRunnerPlugin::<C>::new())
            .add(ProcGenSpawnerPlugin::<C, A>::new())
    }
}

/// The generators that have not succeeded yet.
#[derive(Resource, Clone, Debug, Default)]
pub struct PendingGenerations {
    pendings: HashSet<Entity>,
}

/// Adds each new generator to the [`PendingGenerations`].
pub fn register_new_generations<C: CoordinateSystem>(
    mut pending_generations: ResMut<PendingGenerations>,
    new_generations: Query<Entity, Added<Generator<C, RegularGrid<C>>>>,
) {
    pending_generations.pendings.extend(&new_generations);
}

/// Runs the [`PendingGenerations`].
pub fn generate_and_spawn<C: CoordinateSystem>(
    mut commands: Commands,
    mut pending_generations: ResMut<PendingGenerations>,
    mut generators: Query<&mut Generator<C, RegularGrid<C>>>,
) {
    pending_generations.pendings.retain(|&entity| {
        let Ok(mut generator) = generators.get_mut(entity) else {
            // It can have another coordinate system.
            return true;
        };
        match generator.generate_grid() {
            Ok((_info, grid_data)) => {
                #[cfg(feature = "log")]
                info!(
                    "Generation of {entity} done after {} tries, with the seed {}, on the grid: {}",
                    _info.try_count,
                    generator.seed(),
                    generator.grid()
                );
                commands.trigger(GridGeneratedEvent { entity, grid_data });
                false
            }
            Err(_error) => {
                #[cfg(feature = "log")]
                warn!(
                    "Generation of {entity} failed: {_error}, with the seed {}, on the grid: {}",
                    generator.seed(),
                    generator.grid()
                );
                true
            }
        }
    });
}
