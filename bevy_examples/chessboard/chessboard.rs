use bevy::prelude::*;

use bevy_ghx_proc_gen::assets::ModelsAssets;
use bevy_ghx_proc_gen::default_bundles::PbrMesh;
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::ModelCollection;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::Cartesian2D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::simple_plugin::ProcGenSimplePlugins;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;

const CUBE_SIZE: f32 = 1.;
const CELL_SIZE: Vec3 = Vec3::splat(CUBE_SIZE);

fn setup_scene(mut commands: Commands) {
    // Camera
    commands.spawn((
        Transform::from_translation(Vec3::new(0., -11., 6.)).looking_at(Vec3::ZERO, Vec3::Y),
        Camera3d { ..default() },
    ));

    // Scene lights
    commands.spawn(DirectionalLight {
        illuminance: 5500.,
        ..default()
    });
}

fn setup_generator(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    // A SocketCollection is what we use to create sockets and define their connections
    let mut sockets = SocketCollection::new();
    // For this example, we will only need two sockets
    let (white, black) = (sockets.create(), sockets.create());

    // With the following, a white socket can connect to a black socket and vice-versa
    sockets.add_connection(white, [black]);

    let mut models = ModelCollection::<Cartesian2D>::new();
    // We define 2 very simple models, a white tile model with the `white` socket on each side and a black tile model with the `black` socket on each side
    // We keep track of the models for later
    let white_model = models.create(SocketsCartesian2D::Mono(white)).index();
    let black_model = models.create(SocketsCartesian2D::Mono(black)).instance();

    // We give the models and socket collection to a RulesBuilder and get our Rules
    let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;

    // Like a chess board, let's do an 8x8 2d grid
    let grid = RegularGrid::new_cartesian_2d(8, 8);

    // There are many more parameters you can tweak on a Generator before building it, explore the API.
    let generator = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(grid.clone())
        // Let's ensure that we make a chessboard, with a black square bottom-left
        .with_initial_cells([((0, 0), black_model)])?
        .build()?;

    // Create our assets. We define them in a separate collection for the sake of simplicity
    let cube_mesh = meshes.add(Mesh::from(Cuboid {
        half_size: Vec3::splat(CUBE_SIZE / 2.),
    }));
    let white_mat = materials.add(Color::WHITE);
    let black_mat = materials.add(Color::BLACK);

    let mut models_assets = ModelsAssets::<PbrMesh>::new();
    models_assets.add_asset(
        white_model,
        PbrMesh {
            mesh: cube_mesh.clone(),
            material: white_mat,
        },
    );
    models_assets.add_asset(
        black_model.model_index,
        PbrMesh {
            mesh: cube_mesh.clone(),
            material: black_mat,
        },
    );

    // Add the grid and the generator. The plugins generate the grid and spawn the cells.
    commands.spawn((
        Transform::from_translation(Vec3::new(-4., -4., 0.)),
        grid,
        generator,
        CellsSpawner::new(models_assets, CELL_SIZE, Vec3::ONE),
    ));
    Ok(())
}

fn main() {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins,
        ProcGenSimplePlugins::<Cartesian2D, PbrMesh>::default(),
    ));
    app.add_systems(Startup, (setup_generator, setup_scene));
    app.run();
}
