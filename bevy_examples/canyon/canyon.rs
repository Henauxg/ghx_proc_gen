use std::f32::consts::PI;

use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::color::palettes::css::{GRAY, ORANGE_RED};
use bevy::light::DirectionalLightShadowMap;
use bevy::log::LogPlugin;
use bevy::prelude::*;

use bevy_examples::anim::SpawningScaleAnimation;
use bevy_examples::plugin::ProcGenExamplesPlugin;
use bevy_examples::utils::load_assets;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::view::DebugGridView;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::DebugGridView3dBundle;
use bevy_ghx_proc_gen::debug_plugin::generation::{GenerationControl, GenerationViewMode};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::cell_heuristic::CellSelectionHeuristic;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::{ModelSelectionHeuristic, RngMode};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::Cartesian3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::grid_data::GridData;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;

use rand::Rng;
use rules::{RotationRandomizer, ScaleRandomizer, WindRotation};

use crate::rules::rules_and_assets;

mod rules;

// -----------------  Configurable values ---------------------------
/// Modify this value to control the way the generation is visualized
const GENERATION_VIEW_MODE: GenerationViewMode = GenerationViewMode::Final;

/// Modify to visualize void cells with a transparent asset
const SEE_VOID_CELLS: bool = false;

/// Modify these values to control the map size.
const GRID_HEIGHT: u32 = 6;
const GRID_X: u32 = 30;
const GRID_Z: u32 = 30;
// ------------------------------------------------------------------

const ASSETS_PATH: &str = "canyon";
/// Size of a block in world units
const BLOCK_SIZE: f32 = 1.;
/// Size of a grid cell in world units
const CELL_SIZE: Vec3 = Vec3::splat(BLOCK_SIZE);

const ASSETS_SCALE_FACTOR: f32 = BLOCK_SIZE / 2.;
const ASSETS_SCALE: Vec3 = Vec3::splat(ASSETS_SCALE_FACTOR);

fn setup_scene(mut commands: Commands) {
    // Camera
    let camera_position = Vec3::new(0., 2.5 * GRID_HEIGHT as f32, 1.8 * GRID_Z as f32 / 2.);
    let look_target = Vec3::new(0., 0., 0.);
    commands.spawn((
        Name::new("Camera"),
        Transform::from_translation(camera_position).looking_at(look_target, Vec3::Y),
        Camera3d::default(),
        FreeCamera {
            walk_speed: 30.0,
            run_speed: 50.0,
            scroll_factor: 0.0,
            ..default()
        },
    ));

    // Scene lights
    commands.insert_resource(GlobalAmbientLight {
        color: Color::Srgba(ORANGE_RED),
        brightness: 0.05,
        ..default()
    });
    commands.spawn((
        Name::new("Main light"),
        Transform {
            translation: Vec3::new(5.0, 10.0, 2.0),
            rotation: Quat::from_euler(EulerRot::ZYX, 0., -PI / 5., -PI / 3.),
            ..default()
        },
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 4000.,
            color: Color::srgb(1.0, 0.85, 0.65),
            ..default()
        },
    ));
    commands.spawn((
        Name::new("Back light"),
        Transform {
            translation: Vec3::new(5.0, 10.0, 2.0),
            rotation: Quat::from_euler(EulerRot::ZYX, 0., PI * 4. / 5., -PI / 3.),
            ..default()
        },
        DirectionalLight {
            shadow_maps_enabled: false,
            illuminance: 2000.,
            color: Color::Srgba(ORANGE_RED),
            ..default()
        },
    ));
}

fn setup_generator(mut commands: Commands, asset_server: Res<AssetServer>) -> Result {
    let (
        void_instance,
        sand_instance,
        water_instance,
        bridge_instance,
        assets_definitions,
        models,
        socket_collection,
    ) = rules_and_assets();

    // Create generator
    let rules = RulesBuilder::new_cartesian_3d(models, socket_collection).build()?;
    let grid = RegularGrid::new_cartesian_3d(GRID_X, GRID_HEIGHT, GRID_Z);

    let mut initial_constraints = GridData::from_fn(grid.clone(), |_| None);
    // Force void cells on the upmost layer
    let void_ref = Some(void_instance);
    initial_constraints.set_all_y(GRID_HEIGHT - 1, void_ref);
    // Force void cells on the grid's "borders"
    initial_constraints.set_all_x(0, void_ref);
    initial_constraints.set_all_x(GRID_X - 1, void_ref);
    initial_constraints.set_all_z(0, void_ref);
    initial_constraints.set_all_z(GRID_Z - 1, void_ref);
    // Force sand cells on the grid's "borders" ground
    let sand_ref = Some(sand_instance);
    initial_constraints.set_all_xy(0, 0, sand_ref);
    initial_constraints.set_all_xy(GRID_X - 1, 0, sand_ref);
    initial_constraints.set_all_yz(0, 0, sand_ref);
    initial_constraints.set_all_yz(0, GRID_Z - 1, sand_ref);
    // Let's force a small lake at the center
    let water_ref = Some(water_instance);
    for x in 2 * GRID_X / 5..3 * GRID_X / 5 {
        for z in 2 * GRID_Z / 5..3 * GRID_Z / 5 {
            let _ = initial_constraints.set((x, 0, z), water_ref);
        }
    }
    // We could hope for a water bridge, or force one !
    let centre = (GRID_X / 2, GRID_HEIGHT / 2, GRID_Z / 2);
    let _ = initial_constraints.set(centre, Some(bridge_instance));

    let mut gen_builder = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(grid.clone())
        .with_max_retry_count(50)
        .with_rng(RngMode::RandomSeed)
        .with_cell_heuristic(CellSelectionHeuristic::MinimumEntropy)
        .with_model_heuristic(ModelSelectionHeuristic::WeightedProbability)
        // There are other methods to initialize the generation. See with_initial_cells
        .with_initial_grid(initial_constraints)?;
    let observer = gen_builder.add_queued_observer();
    let generator = gen_builder.build()?;

    // Load assets
    let models_assets =
        load_assets::<WorldAsset>(&asset_server, assets_definitions, ASSETS_PATH, "glb#Scene0");

    commands.spawn((
        Transform::from_translation(Vec3 {
            x: -(grid.size_x() as f32) / 2.,
            y: 0.,
            z: -(grid.size_z() as f32) / 2.,
        }),
        grid,
        generator,
        CellsSpawner::new(
            models_assets,
            CELL_SIZE,
            // We spawn assets with a scale of 0 since we animate their scale in the examples
            Vec3::ZERO,
        ),
        observer,
        DebugGridView3dBundle {
            view: DebugGridView {
                display_grid: false,
                ..DebugGridView::new(Color::Srgba(GRAY), CELL_SIZE)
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
    let mut app = App::new();
    app.insert_resource(DirectionalLightShadowMap { size: 4096 });
    app.add_plugins((
        DefaultPlugins.set(LogPlugin {
            filter: "info,wgpu_core=error,wgpu_hal=error,ghx_proc_gen=debug".into(),
            level: bevy::log::Level::DEBUG,
            ..default()
        }),
        FreeCameraPlugin,
        ProcGenExamplesPlugin::<Cartesian3D, Handle<WorldAsset>>::new(
            GENERATION_VIEW_MODE,
            ASSETS_SCALE,
        ),
    ));
    app.add_systems(Startup, (setup_generator, setup_scene))
        .add_systems(
            Update,
            (apply_wind, randomize_spawn_scale, randomize_spawn_rotation),
        );

    app.run();
}

pub fn apply_wind(
    time: Res<Time>,
    mut altered_transforms: Query<&mut Transform, With<WindRotation>>,
) {
    for mut transform in altered_transforms.iter_mut() {
        transform.rotation = Quat::from_rotation_z(2. * time.elapsed_secs_wrapped());
    }
}

pub fn randomize_spawn_scale(
    mut commands: Commands,
    mut altered_transforms: Query<(Entity, &mut SpawningScaleAnimation), With<ScaleRandomizer>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut spawning_scale_animation) in altered_transforms.iter_mut() {
        spawning_scale_animation.final_scale *= rng.gen_range(0.7..1.3);
        commands.entity(entity).remove::<ScaleRandomizer>();
    }
}

pub fn randomize_spawn_rotation(
    mut commands: Commands,
    mut altered_transforms: Query<(Entity, &mut Transform), With<RotationRandomizer>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut transform) in altered_transforms.iter_mut() {
        transform.rotate_y(rng.gen_range(-45.0..45.0));
        commands.entity(entity).remove::<RotationRandomizer>();
    }
}
