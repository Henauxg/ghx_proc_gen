//! The plugin that spawns the assets of the generated cells.

use std::marker::PhantomData;
use std::sync::Arc;

use bevy::app::{App, Plugin};
use bevy::camera::visibility::Visibility;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::lifecycle::Add;
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
use bevy::ecs::system::{Commands, Query};
use bevy::math::Vec3;
use ghx_proc_gen::generator::model::{ModelIndex, ModelInstance};
use ghx_proc_gen::generator::Generator;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::grid::GridIndex;
use ghx_proc_gen::ghx_grid::layout::{GridLayout, HexTop};
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

use crate::assets::{BundleInserter, ModelsAssets};
use crate::events::{CellsGeneratedEvent, GenerationResetEvent, GridGeneratedEvent};
use crate::grid_cell::{GridCell, VoidCells};
use crate::named_observer::add_named_observer;

/// Spawns the assets of each generated cell as children of the generator, and removes them when the
/// generator starts again.
///
/// The entity of the generator needs a [`CellsSpawner`]. Add one plugin for each coordinate system
/// and type of asset that you use.
#[derive(Default, Clone, Copy, Debug)]
pub struct ProcGenSpawnerPlugin<C: CoordinateSystem, A: BundleInserter> {
    typestate: PhantomData<(C, A)>,
}

impl<C: CoordinateSystem, A: BundleInserter> Plugin for ProcGenSpawnerPlugin<C, A> {
    fn build(&self, app: &mut App) {
        add_named_observer!(default_grid_spawner::<C, A>, app);
        add_named_observer!(default_cell_despawner::<C>, app);
        add_named_observer!(default_cell_spawner::<C, A>, app);
        add_named_observer!(insert_void_cells_to_new_generations::<C, A>, app);
    }
}

impl<C: CoordinateSystem, A: BundleInserter> ProcGenSpawnerPlugin<C, A> {
    /// Creates the plugin.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// The assets of a generator, and where to spawn them.
#[derive(Component, Clone, Debug)]
#[require(Visibility)]
#[non_exhaustive]
pub struct CellsSpawner<A: BundleInserter> {
    /// The assets of each model. Several generators can share them.
    pub assets: Arc<ModelsAssets<A>>,
    /// The size of a cell on each axis. On a hex grid, it is the size of the box around a cell:
    /// see [`GridLayout::cell_size`].
    pub cell_size: Vec3,
    /// The scale of the spawned assets.
    pub spawn_scale: Vec3,
    /// Whether an asset has a larger Z if its cell is lower on the screen. In 2D, sprites are then
    /// drawn over those that are higher.
    pub z_offset_from_y: bool,
    /// What is at the top of a cell of a hex grid. With a flat top, the grid is turned, but not the
    /// assets.
    pub hex_top: HexTop,
}

impl<A: BundleInserter> CellsSpawner<A> {
    /// Creates a spawner without `z_offset_from_y`. Hexes have a pointy top.
    #[must_use]
    pub fn new(models_assets: ModelsAssets<A>, cell_size: Vec3, spawn_scale: Vec3) -> Self {
        Self {
            assets: Arc::new(models_assets),
            cell_size,
            spawn_scale,
            z_offset_from_y: false,
            hex_top: HexTop::default(),
        }
    }

    /// Changes [`z_offset_from_y`](Self::z_offset_from_y).
    #[must_use]
    pub fn with_z_offset_from_y(self, z_offset_from_y: bool) -> Self {
        Self {
            z_offset_from_y,
            ..self
        }
    }

    /// Changes [`hex_top`](Self::hex_top).
    #[must_use]
    pub fn with_hex_top(self, hex_top: HexTop) -> Self {
        Self { hex_top, ..self }
    }

    /// Returns the layout that converts between cells and points, relative to the generator.
    #[must_use]
    pub fn layout(&self) -> GridLayout {
        GridLayout::new(self.cell_size.to_array()).with_hex_top(self.hex_top)
    }
}

/// Spawns the assets of a cell as children of the entity `generator`.
///
/// [`ProcGenSpawnerPlugin`] calls this function. Call it yourself if you do not use this plugin.
pub fn spawn_cell<C: CoordinateSystem, A: BundleInserter>(
    commands: &mut Commands,
    generator: Entity,
    grid: &RegularGrid<C>,
    cell_spawner: &CellsSpawner<A>,
    instance: &ModelInstance,
    cell_index: GridIndex,
) {
    let assets = cell_spawner.assets.get(&instance.model_index);
    let (Some(assets), Some(cell)) = (assets, grid.pos_from_index(cell_index)) else {
        return;
    };

    let layout = cell_spawner.layout();
    let centre = Vec3::from(layout.cell_centre(grid, cell));
    let z_offset = if cell_spawner.z_offset_from_y {
        let [_, grid_height, _] = layout.grid_size(grid);
        let bottom = centre.y - cell_spawner.cell_size.y / 2.0;
        cell_spawner.cell_size.z * (1.0 - bottom / grid_height)
    } else {
        0.0
    };
    for asset in assets {
        let delta = grid.coord_system().offset_at(cell, asset.grid_offset);
        let mut translation = centre + Vec3::from(layout.offset::<C>(cell, delta));
        translation += asset.world_offset;
        translation.z += z_offset;

        let mut entity = commands.spawn(GridCell(cell_index));
        asset.assets_bundle.insert_bundle(
            &mut entity,
            translation,
            cell_spawner.spawn_scale,
            instance.rotation,
        );
        (asset.spawn_commands)(&mut entity);
        let entity = entity.id();
        commands.entity(generator).add_child(entity);
    }
}

/// Adds a [`VoidCells`] to each new generator that has none.
pub fn insert_void_cells_to_new_generations<C: CoordinateSystem, A: BundleInserter>(
    new_generator: On<Add<Generator<C, RegularGrid<C>>>>,
    mut commands: Commands,
    new_generations: Query<(&Generator<C, RegularGrid<C>>, &CellsSpawner<A>), Without<VoidCells>>,
) {
    let entity = new_generator.event().entity;
    let Ok((generator, cells_spawner)) = new_generations.get(entity) else {
        return;
    };
    let models = (0..generator.rules().original_models_count()).map(ModelIndex::new);
    let assets = &cells_spawner.assets;
    let void_models = models.filter(|model| assets.get(model).is_none_or(Vec::is_empty));
    commands
        .entity(entity)
        .insert(VoidCells(void_models.collect()));
}

/// Spawns every cell of a grid that was generated at once.
pub fn default_grid_spawner<C: CoordinateSystem, A: BundleInserter>(
    grid_generated: On<GridGeneratedEvent<C>>,
    mut commands: Commands,
    generators: Query<(&CellsSpawner<A>, &Generator<C, RegularGrid<C>>)>,
) {
    let GridGeneratedEvent { entity, grid_data } = grid_generated.event();
    let Ok((cell_spawner, generator)) = generators.get(*entity) else {
        return;
    };
    for (cell_index, instance) in grid_data.iter().enumerate() {
        spawn_cell(
            &mut commands,
            *entity,
            generator.grid(),
            cell_spawner,
            instance,
            cell_index,
        );
    }
}

/// Removes the cells of a generator that starts again.
pub fn default_cell_despawner<C: CoordinateSystem>(
    reset: On<GenerationResetEvent>,
    mut commands: Commands,
    generators: Query<&Children, With<Generator<C, RegularGrid<C>>>>,
    existing_cells: Query<Entity, With<GridCell>>,
) {
    let Ok(children) = generators.get(reset.event().0) else {
        return;
    };
    let cells = existing_cells.iter_many(children).flatten();
    for cell in cells {
        commands.entity(cell).despawn();
    }
}

/// Spawns the cells that just got their model.
pub fn default_cell_spawner<C: CoordinateSystem, A: BundleInserter>(
    cells_generated: On<CellsGeneratedEvent>,
    mut commands: Commands,
    generators: Query<(&CellsSpawner<A>, &Generator<C, RegularGrid<C>>)>,
) {
    let CellsGeneratedEvent { entity, cells } = cells_generated.event();
    let Ok((cell_spawner, generator)) = generators.get(*entity) else {
        return;
    };
    for cell in cells {
        spawn_cell(
            &mut commands,
            *entity,
            generator.grid(),
            cell_spawner,
            &cell.model_instance,
            cell.cell_index,
        );
    }
}
