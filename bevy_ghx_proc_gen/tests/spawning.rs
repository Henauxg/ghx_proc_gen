//! Where the plugins spawn the assets of the cells, and when they remove them.
#![cfg(test)]
#![cfg(feature = "simple-plugin")]

use std::collections::{BTreeMap, HashMap};

use bevy::app::App;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::system::EntityCommands;
use bevy::math::Vec3;
use bevy::transform::components::Transform;
use bevy_ghx_proc_gen::assets::{BundleInserter, ModelAsset, ModelsAssets};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::{ModelCollection, ModelIndex, ModelTemplate};
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{
    Socket, SocketCollection, SocketsCartesian2D, SocketsCartesian3D, SocketsHex2D, SocketsHex3D,
};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::{Cartesian2D, Cartesian3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::grid::CellIndex;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::{Hex2D, Hex3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::layout::HexTop;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::position::GridDelta;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::rotation::GridRotation;
use bevy_ghx_proc_gen::simple_plugin::ProcGenSimplePlugins;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;
use bevy_ghx_proc_gen::{GenerationResetEvent, GridCell, VoidCells};

/// An asset that only has a transform.
#[derive(Clone, Copy, Debug, Default)]
struct Empty;

impl BundleInserter for Empty {
    fn insert_bundle(
        &self,
        commands: &mut EntityCommands,
        translation: Vec3,
        scale: Vec3,
        _rotation: GridRotation,
    ) {
        commands.insert(Transform::from_translation(translation).with_scale(scale));
    }
}

#[derive(Component)]
struct FromSpawnCommands;

/// A coordinate system whose rules can have one model that fits everywhere.
trait System: CoordinateSystem {
    fn rules(models: ModelCollection<Self>, sockets: SocketCollection) -> RulesBuilder<Self>;
    fn free_model(socket: Socket) -> ModelTemplate<Self>;
}

macro_rules! impl_system {
    ($system:ident, $new:ident, $sockets:ident) => {
        impl System for $system {
            fn rules(
                models: ModelCollection<Self>,
                sockets: SocketCollection,
            ) -> RulesBuilder<Self> {
                RulesBuilder::$new(models, sockets)
            }

            fn free_model(socket: Socket) -> ModelTemplate<Self> {
                $sockets::Mono(socket).into_template()
            }
        }
    };
}
impl_system!(Cartesian2D, new_cartesian_2d, SocketsCartesian2D);
impl_system!(Cartesian3D, new_cartesian_3d, SocketsCartesian3D);
impl_system!(Hex2D, new_hex_2d, SocketsHex2D);
impl_system!(Hex3D, new_hex_3d, SocketsHex3D);

fn new_app<C: System>() -> App {
    let mut app = App::new();
    app.add_plugins(ProcGenSimplePlugins::<C, Empty>::default());
    app
}

/// Adds a generator with one model, which has these assets.
fn add_generator<C: System>(
    app: &mut App,
    grid: &RegularGrid<C>,
    assets: impl IntoIterator<Item = ModelAsset<Empty>>,
    with_spawner: impl FnOnce(CellsSpawner<Empty>) -> CellsSpawner<Empty>,
) -> Entity {
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::<C>::new();
    let model = models.create(C::free_model(socket)).index();
    let mut models_assets = ModelsAssets::new();
    for asset in assets {
        models_assets.add(model, asset);
    }
    let generator = GeneratorBuilder::new()
        .with_rules(C::rules(models, sockets).build().unwrap())
        .with_grid(grid.clone())
        .build()
        .unwrap();
    let spawner = CellsSpawner::new(models_assets, Vec3::new(2.0, 4.0, 10.0), Vec3::splat(3.0));
    let world = app.world_mut();
    world
        .spawn((grid.clone(), generator, with_spawner(spawner)))
        .id()
}

fn asset(grid_offset: GridDelta, world_offset: Vec3) -> ModelAsset<Empty> {
    ModelAsset {
        assets_bundle: Empty,
        spawn_commands: |commands| {
            commands.insert(FromSpawnCommands);
        },
        grid_offset,
        world_offset,
    }
}

fn centred() -> ModelAsset<Empty> {
    asset(GridDelta::default(), Vec3::ZERO)
}

/// Returns where the assets of each cell of a generator are.
fn spawned(app: &mut App, generator: Entity) -> BTreeMap<CellIndex, Vec<Vec3>> {
    let mut cells: BTreeMap<CellIndex, Vec<Vec3>> = BTreeMap::new();
    let world = app.world_mut();
    let mut query = world.query::<(&GridCell, &ChildOf, &Transform, &FromSpawnCommands)>();
    for (&GridCell(index), parent, transform, _) in query.iter(world) {
        if parent.parent() == generator {
            assert_eq!(transform.scale, Vec3::splat(3.0));
            cells.entry(index).or_default().push(transform.translation);
        }
    }
    cells
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!(
        actual.distance(expected) < 0.001,
        "{actual} is not {expected}"
    );
}

#[test]
fn square_cells_are_at_multiples_of_the_cell_size() {
    let mut app = new_app::<Cartesian3D>();
    let grid = RegularGrid::new_cartesian_3d(3, 2, 2);
    let shifted = asset(GridDelta::new(0, -1, 2), Vec3::new(0.5, 0.0, 0.0));
    let generator = add_generator(&mut app, &grid, [centred(), shifted], |spawner| spawner);
    app.update();

    let cells = spawned(&mut app, generator);
    assert_eq!(cells.len(), 12);
    let last = grid.index_from_pos((2, 1, 1).into()).unwrap();
    let [centre, shifted] = cells[&last][..] else {
        panic!("a cell does not have two assets");
    };
    assert_close(centre, Vec3::new(5.0, 6.0, 15.0));
    // One layer lower and two rows further, even though this row is outside the grid.
    assert_close(shifted, Vec3::new(5.5, 2.0, 35.0));
}

#[test]
fn lower_square_cells_are_drawn_in_front() {
    let mut app = new_app::<Cartesian2D>();
    let grid = RegularGrid::new_cartesian_2d(1, 4);
    let generator = add_generator(&mut app, &grid, [centred()], |spawner| {
        spawner.with_z_offset_from_y(true)
    });
    app.update();

    let cells = spawned(&mut app, generator);
    let z: Vec<f32> = cells.values().map(|cell| cell[0].z).collect();
    assert_eq!(z, [15.0, 12.5, 10.0, 7.5]);
}

#[test]
fn odd_rows_of_hexes_are_shifted() {
    let mut app = new_app::<Hex2D>();
    let grid = RegularGrid::new_hex_2d(3, 3);
    // From an even row, this is the neighbour above, on the right.
    let above = asset(GridDelta::new(0, 1, 0), Vec3::ZERO);
    let generator = add_generator(&mut app, &grid, [centred(), above], |spawner| spawner);
    app.update();

    let cells = spawned(&mut app, generator);
    assert_eq!(cells.len(), 9);
    // The rows are 3/4 of a cell apart.
    let [first_row, second_row] = [0, 3].map(|index| &cells[&CellIndex::new(index)]);
    assert_close(first_row[0], Vec3::new(1.0, 2.0, 5.0));
    assert_close(first_row[1], Vec3::new(2.0, 5.0, 5.0));
    assert_close(second_row[0], Vec3::new(2.0, 5.0, 5.0));
    assert_close(second_row[1], Vec3::new(3.0, 8.0, 5.0));
}

#[test]
fn a_flat_top_turns_the_grid() {
    let mut app = new_app::<Hex3D>();
    let grid = RegularGrid::new_hex_3d(3, 1, 2);
    let generator = add_generator(&mut app, &grid, [centred()], |spawner| {
        spawner.with_hex_top(HexTop::Flat)
    });
    app.update();

    let cells = spawned(&mut app, generator);
    // A row of the grid follows Z, where a cell is 10 long. The next row is 3/4 of a cell further
    // on X, where a cell is 2 long.
    let [first, next_in_row, next_row] = [0, 1, 3].map(|index| cells[&CellIndex::new(index)][0]);
    let along_row = next_in_row - first;
    assert_close(along_row.abs(), Vec3::new(0.0, 0.0, 10.0));
    let across_rows = next_row - first;
    assert_close(across_rows.abs(), Vec3::new(1.5, 0.0, 5.0));
}

#[test]
fn a_reset_only_removes_the_cells_of_its_generator() {
    let mut app = new_app::<Hex2D>();
    let grid = RegularGrid::new_hex_2d(2, 2);
    let [first, second] =
        [(); 2].map(|()| add_generator(&mut app, &grid, [centred()], |spawner| spawner));
    let other_child = app.world_mut().spawn(ChildOf(first)).id();
    app.update();
    assert_eq!(spawned(&mut app, first).len(), 4);

    app.world_mut().trigger(GenerationResetEvent(first));
    app.world_mut().flush();
    assert_eq!(spawned(&mut app, first).len(), 0);
    assert_eq!(spawned(&mut app, second).len(), 4);
    assert!(app.world().get_entity(other_child).is_ok());
}

#[test]
fn a_model_without_assets_is_void() {
    let mut app = new_app::<Hex2D>();
    let grid = RegularGrid::new_hex_2d(2, 2);
    let with_assets = add_generator(&mut app, &grid, [centred()], |spawner| spawner);
    let without_assets = add_generator(&mut app, &grid, [], |spawner| spawner);
    app.update();

    assert_eq!(spawned(&mut app, without_assets).len(), 0);
    let void_cells = |entity| &app.world().get::<VoidCells>(entity).unwrap().0;
    assert!(void_cells(with_assets).is_empty());
    assert!(void_cells(without_assets).contains(&ModelIndex::new(0)));
}

#[test]
fn a_model_with_an_empty_list_of_assets_is_void() {
    let mut app = new_app::<Hex2D>();
    let grid = RegularGrid::new_hex_2d(2, 2);
    let model = ModelIndex::new(0);
    let entity = add_generator(&mut app, &grid, [], |spawner| {
        let assets = ModelsAssets::new_from_map(HashMap::from([(model, Vec::new())]));
        CellsSpawner::new(assets, spawner.cell_size, spawner.spawn_scale)
    });
    app.update();
    let void_cells = app.world().get::<VoidCells>(entity).unwrap();
    assert!(void_cells.contains(&model));
}

#[test]
fn square_and_hex_generators_run_in_the_same_app() {
    let mut app = new_app::<Cartesian2D>();
    app.add_plugins(ProcGenSimplePlugins::<Hex2D, Empty>::default());
    let square_grid = RegularGrid::new_cartesian_2d(2, 2);
    let square = add_generator(&mut app, &square_grid, [centred()], |spawner| spawner);
    let hex_grid = RegularGrid::new_hex_2d(3, 2);
    let hex = add_generator(&mut app, &hex_grid, [centred()], |spawner| spawner);
    app.update();
    app.update();

    assert_eq!(spawned(&mut app, square).len(), 4);
    assert_eq!(spawned(&mut app, hex).len(), 6);
}
