//! Generates islands on a hex grid. The tiles fall from the sky, one after the other.

use std::f32::consts::PI;
use std::ops::Range;
use std::time::Duration;

use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::color::palettes::css::GRAY;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use bevy_examples::anim::{ease_fall_and_settle, SpawnAnimation, SpawnStyle};
use bevy_examples::plugin::ProcGenExamplesPlugin;
use bevy_ghx_proc_gen::assets::ModelsAssets;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::view::DebugGridView;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::DebugGridView3dBundle;
use bevy_ghx_proc_gen::debug_plugin::generation::{GenerationControl, GenerationViewMode};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::ModelCollection;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::SocketCollection;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::Hex3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::rotation::HexRotation;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::layout::{GridLayout, HexTop};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;

use crate::islands::{choose_islands, choose_sea, Island};
use crate::motion::{Drifting, MotionPlugin};
use crate::tiles::{load_model, Sockets, Tiles, HILL_TILE, MOUNTAIN_TILE, OTHER_TILES, SEA_TILE};

mod islands;
mod motion;
mod tiles;

// -----------------  Configurable values ---------------------------
/// Modify this value to control the way the generation is visualized
const GENERATION_VIEW_MODE: GenerationViewMode = GenerationViewMode::StepByStepTimed {
    steps_count: 4,
    interval: Duration::from_millis(20),
};

/// Modify these values to control the map size.
const GRID_X: u32 = 38;
const GRID_Z: u32 = 30;
/// There are fewer islands if the map has no place for all of them.
const MAX_ISLANDS_COUNT: usize = 6;

/// Modify these values to control the way the tiles fall.
const FALL_HEIGHT: f32 = 7.;
const FALL_DURATION_SEC: f32 = 1.1;

const CLOUDS_COUNT: u32 = 6;
const CLOUDS_HEIGHT: Range<f32> = 3.5..5.;
// ------------------------------------------------------------------

/// The size of the tiles in the assets.
const TILE_WIDTH: f32 = 1.;
const TILE_HEIGHT: f32 = 0.5;

fn setup_scene(mut commands: Commands) {
    commands.spawn((
        Transform::from_xyz(0., 25., 31.).looking_at(Vec3::new(0., 0., 1.), Vec3::Y),
        Camera3d::default(),
        // This keeps the colors of the assets.
        Tonemapping::Linear,
        Projection::from(PerspectiveProjection {
            fov: PI / 5.,
            ..default()
        }),
        FreeCamera {
            walk_speed: 20.0,
            run_speed: 45.0,
            scroll_factor: 0.0,
            ..default()
        },
    ));
    commands.spawn((
        Transform::from_xyz(-6., 9., 5.).looking_at(Vec3::ZERO, Vec3::Y),
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 4400.,
            color: Color::srgb(1.0, 0.95, 0.86),
            ..default()
        },
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 38.,
            maximum_distance: 75.,
            ..default()
        }
        .build(),
    ));
}

fn setup_clouds(mut commands: Commands, asset_server: Res<AssetServer>) {
    use rand::RngExt;

    let mut random = rand::rng();
    let reach = GRID_X as f32 * TILE_WIDTH / 2.;
    // The rows of a hex grid are closer to each other than its columns.
    let depth = GRID_Z as f32 * TILE_WIDTH * 0.87;
    for cloud in 0..CLOUDS_COUNT {
        let cloud_asset = load_model(&asset_server, "cloud");
        // Each cloud has its own part of the map, so that they don't go through each other.
        let place = (cloud as f32 + random.random_range(0.2..0.8)) / CLOUDS_COUNT as f32;
        commands
            .spawn((
                WorldAssetRoot(cloud_asset),
                Transform::from_xyz(
                    random.random_range(-reach..reach),
                    random.random_range(CLOUDS_HEIGHT),
                    (place - 0.5) * depth,
                )
                .with_scale(Vec3::ZERO),
                Drifting {
                    speed: random.random_range(0.3..0.7),
                    reach,
                    full_scale: random.random_range(0.8..1.5),
                },
            ))
            .observe(ignore_cloud_picking);
    }
}

/// The mouse can point at the tiles behind a cloud. The meshes of a cloud are known once its scene
/// is ready.
fn ignore_cloud_picking(
    cloud: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
) {
    for part in children.iter_descendants(cloud.entity) {
        commands.entity(part).insert(Pickable::IGNORE);
    }
}

fn setup_generator(mut commands: Commands, asset_server: Res<AssetServer>) -> Result {
    use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;

    let mut collection = SocketCollection::new();
    let mut tiles = Tiles {
        asset_server: &asset_server,
        sockets: Sockets::new(&mut collection),
        models: ModelCollection::new(),
        assets: ModelsAssets::new(),
    };
    let sea = tiles.add(&SEA_TILE);
    let mountain = tiles.add(&MOUNTAIN_TILE);
    let hill = tiles.add(&HILL_TILE);
    for tile in &OTHER_TILES {
        tiles.add(tile);
    }
    let Tiles { models, assets, .. } = tiles;

    let grid = RegularGrid::new_hex_3d(GRID_X, 1, GRID_Z);
    let mut random = rand::rng();
    let islands = choose_islands(&grid, &mut random);
    let sea_cells = choose_sea(&grid, &islands, &mut random)
        .into_iter()
        .map(|cell| (cell, (sea, HexRotation::Rot0)));
    let mut gen_builder = GeneratorBuilder::new()
        .with_rules(RulesBuilder::new_hex_3d(models, collection).build()?)
        .with_grid(grid.clone())
        .with_max_retry_count(50)
        .with_initial_cells(sea_cells)?;
    for Island { middle, radius } in islands {
        let directions = grid.coord_system().directions().iter();
        let hill_cells = directions
            .filter_map(|&direction| grid.step_by(middle, direction, radius as i32))
            .map(|cell| (cell, (hill, HexRotation::Rot0)));
        gen_builder = gen_builder
            .with_initial_cells([(middle, (mountain, HexRotation::Rot0))])?
            .with_initial_cells(hill_cells)?;
    }
    let observer = gen_builder.add_queued_observer();
    let generator = gen_builder.build()?;

    let layout = GridLayout::regular::<Hex3D>(TILE_WIDTH, TILE_HEIGHT, HexTop::Pointy);
    let cell_size = Vec3::from(layout.cell_size);
    commands.spawn((
        Transform::from_translation(-Vec3::from(layout.grid_size(&grid)) / 2.),
        grid,
        generator,
        observer,
        // We spawn assets with a scale of 0 since we animate them in the examples
        CellsSpawner::new(assets, cell_size, Vec3::ZERO),
        DebugGridView3dBundle {
            view: DebugGridView {
                display_grid: false,
                ..DebugGridView::new(Color::Srgba(GRAY), cell_size)
            },
            ..default()
        },
    ));
    commands.insert_resource(GenerationControl {
        pause_on_error: false,
        ..default()
    });
    Ok(())
}

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.62, 0.76, 0.9)))
        .insert_resource(DirectionalLightShadowMap { size: 4096 })
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.8, 0.9, 1.0),
            brightness: 480.,
            ..default()
        })
        .add_plugins((
            DefaultPlugins,
            FreeCameraPlugin,
            ProcGenExamplesPlugin::<Hex3D, Handle<WorldAsset>>::new(
                GENERATION_VIEW_MODE,
                Vec3::ONE,
            )
            .with_spawn_animation(SpawnAnimation::new(
                SpawnStyle::Fall {
                    height: FALL_HEIGHT,
                },
                FALL_DURATION_SEC,
                Vec3::ONE,
                ease_fall_and_settle,
            )),
            MotionPlugin,
        ))
        .add_systems(Startup, (setup_generator, setup_scene, setup_clouds))
        .run();
}
