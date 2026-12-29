//! Bevy plugins for [`ghx_proc_gen`], which this crate exports as [`proc_gen`]. They run generators
//! and spawn the models, on square and hex grids in 2D and 3D.
//!
#![cfg_attr(
    all(feature = "simple-plugin", feature = "default-bundle-inserters"),
    doc = "```no_run"
)]
#![cfg_attr(
    not(all(feature = "simple-plugin", feature = "default-bundle-inserters")),
    doc = "```ignore"
)]
//! use bevy::prelude::*;
//! use bevy_ghx_proc_gen::assets::ModelsAssets;
//! use bevy_ghx_proc_gen::default_bundles::PbrMesh;
//! use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
//! use bevy_ghx_proc_gen::proc_gen::generator::model::ModelCollection;
//! use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
//! use bevy_ghx_proc_gen::proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
//! use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::Cartesian2D;
//! use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
//! use bevy_ghx_proc_gen::simple_plugin::ProcGenSimplePlugins;
//! use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;
//!
//! fn main() {
//!     App::new()
//!         .add_plugins((
//!             DefaultPlugins,
//!             ProcGenSimplePlugins::<Cartesian2D, PbrMesh>::default(),
//!         ))
//!         .add_systems(Startup, spawn_generator)
//!         .run();
//! }
//!
//! fn spawn_generator(
//!     mut commands: Commands,
//!     mut meshes: ResMut<Assets<Mesh>>,
//!     mut materials: ResMut<Assets<StandardMaterial>>,
//! ) -> Result {
//!     let mut sockets = SocketCollection::new();
//!     let (white, black) = (sockets.create(), sockets.create());
//!     sockets.add_connection(white, [black]);
//!
//!     let mesh = meshes.add(Cuboid::from_length(1.0));
//!     let mut models = ModelCollection::new();
//!     let mut assets = ModelsAssets::new();
//!     for (socket, color) in [(white, Color::WHITE), (black, Color::BLACK)] {
//!         let model = models.create(SocketsCartesian2D::Mono(socket)).index();
//!         let (mesh, material) = (mesh.clone(), materials.add(color));
//!         assets.add_asset(model, PbrMesh { mesh, material });
//!     }
//!
//!     let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;
//!     let grid = RegularGrid::new_cartesian_2d(8, 8);
//!     let generator = GeneratorBuilder::new()
//!         .with_rules(rules)
//!         .with_grid(grid.clone())
//!         .build()?;
//!     commands.spawn((
//!         Transform::from_xyz(-4.0, -4.0, 0.0),
//!         grid,
//!         generator,
//!         CellsSpawner::new(assets, Vec3::ONE, Vec3::ONE),
//!     ));
//!     commands.spawn((Camera3d::default(), Transform::from_xyz(0.0, 0.0, 12.0)));
//!     Ok(())
//! }
//! ```

#![expect(
    clippy::type_complexity,
    reason = "the filters of a Bevy query are nested types"
)]
#![cfg_attr(
    feature = "debug-plugin",
    expect(
        clippy::too_many_arguments,
        reason = "a system has one parameter for each kind of data that it uses"
    )
)]

pub mod assets;
#[cfg(feature = "debug-plugin")]
pub mod debug_plugin;
#[cfg(feature = "default-bundle-inserters")]
pub mod default_bundles;
#[cfg(feature = "simple-plugin")]
pub mod simple_plugin;
pub mod spawner_plugin;

mod events;
mod grid_cell;
mod named_observer;

#[cfg(feature = "egui-edit")]
pub use bevy_egui;
#[cfg(feature = "debug-plugin")]
pub use bevy_ghx_grid;
pub use ghx_proc_gen as proc_gen;

pub use events::{CellsGeneratedEvent, GenerationResetEvent, GridGeneratedEvent};
pub use grid_cell::{
    insert_bundle_from_resource_to_spawned_cells, insert_default_bundle_to_spawned_cells,
    CellBundleToClone, CursorTarget, GridCell, VoidCells,
};
pub use spawner_plugin::spawn_cell;
