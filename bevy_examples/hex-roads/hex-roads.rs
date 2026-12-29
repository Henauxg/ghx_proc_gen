//! Generates a network of roads on a hex grid, step by step. Its meshes need no asset file.

use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use bevy::color::palettes::css::{DARK_SEA_GREEN, GRAY, SANDY_BROWN};
use bevy::prelude::*;

use bevy_examples::plugin::ProcGenExamplesPlugin;
use bevy_ghx_proc_gen::assets::ModelsAssets;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::view::DebugGridView;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::DebugGridView3dBundle;
use bevy_ghx_proc_gen::debug_plugin::generation::GenerationViewMode;
use bevy_ghx_proc_gen::default_bundles::PbrMesh;
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::ModelCollection;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{SocketCollection, SocketsHex3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::Hex3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::direction::HexDirection;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::rotation::HexRotation;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::layout::{GridLayout, HexTop};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::position::GridPosition;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;

// -----------------  Configurable values ---------------------------
/// Modify this value to control the way the generation is visualized
const GENERATION_VIEW_MODE: GenerationViewMode = GenerationViewMode::StepByStepTimed {
    steps_count: 1,
    interval: Duration::from_millis(30),
};

/// Modify these values to control the map size.
const GRID_X: u32 = 20;
const GRID_Z: u32 = 16;
// ------------------------------------------------------------------

const TILE_WIDTH: f32 = 1.;
const TILE_HEIGHT: f32 = 0.2;
const ROAD_WIDTH: f32 = 0.25;
const ROAD_HEIGHT: f32 = 0.04;

fn setup_scene(mut commands: Commands) {
    commands.spawn((
        Transform::from_xyz(0., 14., 13.).looking_at(Vec3::ZERO, Vec3::Y),
        Camera3d::default(),
    ));
    commands.spawn((
        Transform::from_xyz(4., 10., 6.).looking_at(Vec3::ZERO, Vec3::Y),
        DirectionalLight {
            illuminance: 5500.,
            ..default()
        },
    ));
}

struct Tile {
    name: &'static str,
    /// The sides with a road. The sides follow each other counter-clockwise, seen from above, and
    /// `Side0` is on the right.
    sides: &'static [HexDirection],
    /// How many of its rotations differ.
    rotation_count: usize,
    weight: f32,
}

const TILES: [Tile; 4] = [
    Tile {
        name: "meadow",
        sides: &[],
        rotation_count: 1,
        weight: 3.,
    },
    Tile {
        name: "straight",
        sides: &[HexDirection::Side0, HexDirection::Side3],
        rotation_count: 3,
        weight: 2.,
    },
    Tile {
        name: "bend",
        sides: &[HexDirection::Side0, HexDirection::Side2],
        rotation_count: 6,
        weight: 1.,
    },
    Tile {
        name: "junction",
        sides: &[
            HexDirection::Side0,
            HexDirection::Side2,
            HexDirection::Side4,
        ],
        rotation_count: 2,
        weight: 0.5,
    },
];

/// Creates a road from the centre of a tile to each of these sides.
fn road_mesh(layout: &GridLayout, sides: &[HexDirection]) -> Result<Mesh> {
    use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;

    let top = Vec3::Y * (TILE_HEIGHT + ROAD_HEIGHT) / 2.;
    let mut road = Mesh::from(Cylinder::new(ROAD_WIDTH / 2., ROAD_HEIGHT)).translated_by(top);
    for &side in sides {
        let cell = GridPosition::default();
        let to_neighbour = layout.offset::<Hex3D>(cell, Hex3D.delta(cell, side, 1));
        let to_side = Vec3::from(to_neighbour) / 2.;
        let arm = Mesh::from(Cuboid::new(to_side.length(), ROAD_HEIGHT, ROAD_WIDTH))
            .rotated_by(Quat::from_rotation_arc(Vec3::X, to_side.normalize()))
            .translated_by(top + to_side / 2.);
        road.merge(&arm)?;
    }
    Ok(road)
}

fn setup_generator(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    use bevy_ghx_proc_gen::proc_gen::ghx_grid::rotation::Rotation;

    let mut sockets = SocketCollection::new();
    let (grass, road, sky) = (sockets.create(), sockets.create(), sockets.create());
    sockets.add_connections([(grass, [grass]), (road, [road])]);

    let layout = GridLayout::regular::<Hex3D>(TILE_WIDTH, TILE_HEIGHT, HexTop::Pointy);
    let cell_size = Vec3::from(layout.cell_size);
    // A small gap shows the sides of the tiles.
    let hexagon = RegularPolygon::new(cell_size.z / 2. * 0.97, 6);
    let tile_mesh = Mesh::from(Extrusion::new(hexagon, TILE_HEIGHT));
    let tile = PbrMesh {
        mesh: meshes.add(tile_mesh.rotated_by(Quat::from_rotation_x(-FRAC_PI_2))),
        material: materials.add(Color::Srgba(DARK_SEA_GREEN)),
    };
    let road_material = materials.add(Color::Srgba(SANDY_BROWN));

    let mut models = ModelCollection::<Hex3D>::new();
    let mut models_assets = ModelsAssets::<PbrMesh>::new();
    for Tile {
        name,
        sides,
        rotation_count,
        weight,
    } in TILES
    {
        let socket_of = |side| if sides.contains(&side) { road } else { grass };
        let model = models
            .create(SocketsHex3D::Simple {
                side0: socket_of(HexDirection::Side0),
                side1: socket_of(HexDirection::Side1),
                side2: socket_of(HexDirection::Side2),
                side3: socket_of(HexDirection::Side3),
                side4: socket_of(HexDirection::Side4),
                side5: socket_of(HexDirection::Side5),
                up: sky,
                down: sky,
            })
            .with_rotations(HexRotation::ALL.iter().copied().take(rotation_count))
            .with_weight(weight)
            .with_name(name)
            .index();
        models_assets.add_asset(model, tile.clone());
        if !sides.is_empty() {
            let road = PbrMesh {
                mesh: meshes.add(road_mesh(&layout, sides)?),
                material: road_material.clone(),
            };
            models_assets.add_asset(model, road);
        }
    }

    let grid = RegularGrid::new_hex_3d(GRID_X, 1, GRID_Z);
    let mut gen_builder = GeneratorBuilder::new()
        .with_rules(RulesBuilder::new_hex_3d(models, sockets).build()?)
        .with_grid(grid.clone());
    let observer = gen_builder.add_queued_observer();
    let generator = gen_builder.build()?;

    commands.spawn((
        Transform::from_translation(-Vec3::from(layout.grid_size(&grid)) / 2.),
        grid,
        generator,
        observer,
        // We spawn assets with a scale of 0 since we animate their scale in the examples
        CellsSpawner::new(models_assets, cell_size, Vec3::ZERO),
        DebugGridView3dBundle {
            view: DebugGridView::new(Color::Srgba(GRAY), cell_size),
            ..default()
        },
    ));
    Ok(())
}

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            ProcGenExamplesPlugin::<Hex3D, PbrMesh>::new(GENERATION_VIEW_MODE, Vec3::ONE),
        ))
        .add_systems(Startup, (setup_generator, setup_scene))
        .run();
}
