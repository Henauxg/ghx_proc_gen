use std::f32::consts::PI;
use std::sync::Arc;

use bevy::app::{App, Startup};
use bevy::asset::{AssetServer, Assets, Handle};
use bevy::camera::Camera3d;
use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::color::palettes::css::{GRAY, ORANGE_RED};
use bevy::color::Color;
use bevy::ecs::error::Result;
use bevy::ecs::name::Name;
use bevy::light::{DirectionalLight, DirectionalLightShadowMap, GlobalAmbientLight};
use bevy::log::LogPlugin;
use bevy::math::{EulerRot, Quat, Vec3};
use bevy::pbr::{DistanceFog, FogFalloff, MeshMaterial3d, StandardMaterial};
use bevy::prelude::{Commands, Mesh, Mesh3d, Plane3d, PluginGroup, Res, ResMut, Transform};
use bevy::utils::default;
use bevy::world_serialization::WorldAsset;
use bevy::DefaultPlugins;

use bevy_examples::plugin::ProcGenExamplesPlugin;
use bevy_examples::utils::load_assets;

use bevy_ghx_proc_gen::assets::ModelsAssets;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::view::DebugGridView;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::DebugGridView3dBundle;
use bevy_ghx_proc_gen::debug_plugin::generation::GenerationViewMode;
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::Cartesian3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;

use crate::rules::rules_and_assets;

mod rules;

// -----------------  Configurable values ---------------------------
/// Modify this value to control the way the generation is visualized
const GENERATION_VIEW_MODE: GenerationViewMode = GenerationViewMode::Final;

/// Modify these values to control the map size.
const GRID_HEIGHT: u32 = 7;
const GRID_X: u32 = 30;
const GRID_Z: u32 = 70;
// ------------------------------------------------------------------

/// Size of a block in world units
const BLOCK_SIZE: f32 = 1.;
const CELL_SIZE: Vec3 = Vec3::splat(BLOCK_SIZE);

const ASSETS_SCALE_FACTOR: f32 = BLOCK_SIZE / 4.; // Models are 4 units wide
const ASSETS_SCALE: Vec3 = Vec3::splat(ASSETS_SCALE_FACTOR);

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let camera_position = Vec3::new(0., 3. * GRID_HEIGHT as f32, 0.75 * GRID_Z as f32);
    commands.spawn((
        Name::new("Camera"),
        Transform::from_translation(camera_position).looking_at(Vec3::ZERO, Vec3::Y),
        Camera3d::default(),
        FreeCamera {
            walk_speed: 60.0,
            run_speed: 90.0,
            scroll_factor: 0.0,
            ..default()
        },
        DistanceFog {
            color: Color::srgba(0.2, 0.15, 0.1, 1.0),
            falloff: FogFalloff::Linear {
                start: 55.0,
                end: 145.0,
            },
            ..default()
        },
    ));
    commands.spawn((
        Name::new("Ground plane"),
        Transform::from_scale(Vec3::splat(10000.0)).with_translation(Vec3::new(
            0.,
            BLOCK_SIZE / 2.,
            0.,
        )),
        Mesh3d(meshes.add(Mesh::from(Plane3d::default()))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.21, 0.21, 0.21),
            ..default()
        })),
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
            translation: Vec3::new(0.0, 0.0, 0.0),
            rotation: Quat::from_euler(EulerRot::ZYX, 0., -PI / 5., -PI / 3.),
            ..default()
        },
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 3000.,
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
            illuminance: 1250.,
            color: Color::srgb(1.0, 0.85, 0.65),
            ..default()
        },
    ));
}

fn setup_generator(mut commands: Commands, asset_server: Res<AssetServer>) -> Result {
    // Get rules from rules.rs
    let (models_asset_paths, models, socket_collection) = rules_and_assets();

    let rules = Arc::new(RulesBuilder::new_cartesian_3d(models, socket_collection).build()?);
    let grid = RegularGrid::new_cartesian_3d(GRID_X, GRID_HEIGHT, GRID_Z);
    let gen_builder = GeneratorBuilder::new()
        // We share the Rules between all the generators
        .with_shared_rules(rules.clone())
        .with_grid(grid.clone());

    let models_assets: ModelsAssets<Handle<WorldAsset>> =
        load_assets(&asset_server, models_asset_paths, "pillars", "glb#Scene0");
    let cell_spawner = CellsSpawner::new(
        models_assets,
        CELL_SIZE,
        // We spawn assets with a scale of 0 since we animate their scale in the examples
        Vec3::ZERO,
    );

    for i in 0..=1 {
        let mut gen_builder = gen_builder.clone();
        let observer = gen_builder.add_queued_observer();
        let generator = gen_builder.build()?;

        commands.spawn((
            Name::new(format!("Grid n°{i}")),
            Transform::from_translation(Vec3 {
                x: (grid.size_x() as f32) * (i as f32 - 1.),
                y: 0.,
                z: -(grid.size_z() as f32) * 0.5,
            }),
            grid.clone(),
            generator,
            observer,
            // We also share the ModelsAssets between all the generators
            cell_spawner.clone(),
            DebugGridView3dBundle {
                view: DebugGridView {
                    display_grid: false,
                    ..DebugGridView::new(Color::Srgba(GRAY), CELL_SIZE)
                },
                ..default()
            },
        ));
    }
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
    app.add_systems(Startup, (setup_generator, setup_scene));

    app.run();
}
