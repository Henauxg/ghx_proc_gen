//! Generates an island on a hex grid, tile by tile.

use std::f32::consts::PI;
use std::time::Duration;

use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::color::palettes::css::GRAY;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;

use bevy_examples::plugin::ProcGenExamplesPlugin;
use bevy_ghx_proc_gen::assets::ModelsAssets;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::view::DebugGridView;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::DebugGridView3dBundle;
use bevy_ghx_proc_gen::debug_plugin::generation::{GenerationControl, GenerationViewMode};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::{ModelCollection, ModelIndex};
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{Socket, SocketCollection, SocketsHex3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::Hex3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::rotation::HexRotation;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::layout::{GridLayout, HexTop};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::position::GridPosition;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::spawner_plugin::CellsSpawner;

// -----------------  Configurable values ---------------------------
/// Modify this value to control the way the generation is visualized
const GENERATION_VIEW_MODE: GenerationViewMode = GenerationViewMode::StepByStepTimed {
    steps_count: 2,
    interval: Duration::from_millis(20),
};

/// Modify these values to control the map size.
const GRID_X: u32 = 22;
const GRID_Z: u32 = 20;
/// Some hills are always at this distance from the middle of the island.
const ISLAND_RADIUS: u32 = 4;
// ------------------------------------------------------------------

const _: () = assert!(
    ISLAND_RADIUS > 0,
    "ISLAND_RADIUS must be at least 1, because there is a mountain in the middle."
);

/// The number of steps from a hill to the closest deep sea: lowland, beach, shallow sea, deep sea.
const STEPS_TO_DEEP_SEA: u32 = 4;
const _: () = assert!(
    (GRID_X - 1) / 2 >= ISLAND_RADIUS + STEPS_TO_DEEP_SEA
        && (GRID_Z - 1) / 2 >= ISLAND_RADIUS + STEPS_TO_DEEP_SEA,
    "The hills are too close to the edge of the map. Make the map larger, or ISLAND_RADIUS smaller."
);

/// The size of the tiles in the assets.
const TILE_WIDTH: f32 = 1.;
const TILE_HEIGHT: f32 = 0.5;

fn setup_scene(mut commands: Commands) {
    commands.spawn((
        Transform::from_xyz(0., 15., 19.).looking_at(Vec3::new(0., 0., 1.), Vec3::Y),
        Camera3d::default(),
        // This keeps the colors of the assets.
        Tonemapping::Linear,
        Projection::from(PerspectiveProjection {
            fov: PI / 5.,
            ..default()
        }),
        FreeCamera {
            scroll_factor: 0.0,
            ..default()
        },
    ));
    commands.spawn((
        Transform::from_xyz(-6., 9., 5.).looking_at(Vec3::ZERO, Vec3::Y),
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 5000.,
            color: Color::srgb(1.0, 0.95, 0.86),
            ..default()
        },
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 20.,
            maximum_distance: 45.,
            ..default()
        }
        .build(),
    ));
}

/// What a tile is made of. It says which tiles can be beside each other.
#[derive(Clone, Copy)]
enum Terrain {
    DeepSea,
    ShallowSea,
    Beach,
    Lowland,
    Highland,
}

/// How a tile can be turned.
#[derive(Clone, Copy)]
enum Turns {
    /// It always has the same rotation, because it looks the same from each side, or because its
    /// waves must be parallel to those of the other tiles.
    None,
    /// Each rotation is possible.
    All,
}

struct Tile {
    /// The name of its file, without the extension.
    name: &'static str,
    terrain: Terrain,
    turns: Turns,
    /// How often it is chosen, for all its rotations together.
    weight: f32,
}

const fn tile(name: &'static str, terrain: Terrain, turns: Turns, weight: f32) -> Tile {
    Tile {
        name,
        terrain,
        turns,
        weight,
    }
}

const SEA_TILE: Tile = tile("deep_water", Terrain::DeepSea, Turns::None, 6.);
const MOUNTAIN_TILE: Tile = tile("mountain", Terrain::Highland, Turns::All, 1.5);
const HILL_TILE: Tile = tile("hill", Terrain::Highland, Turns::All, 5.);
const OTHER_TILES: [Tile; 13] = [
    tile("deep_water_waves", Terrain::DeepSea, Turns::None, 1.),
    tile("sail_boat", Terrain::DeepSea, Turns::All, 0.15),
    tile("shallow_water", Terrain::ShallowSea, Turns::None, 0.5),
    tile(
        "shallow_water_waves",
        Terrain::ShallowSea,
        Turns::None,
        0.25,
    ),
    tile("shallow_water_rocks", Terrain::ShallowSea, Turns::All, 0.06),
    tile("reeds", Terrain::ShallowSea, Turns::All, 0.06),
    tile("beach", Terrain::Beach, Turns::None, 1.5),
    tile("beach_palms", Terrain::Beach, Turns::All, 0.6),
    tile("meadow", Terrain::Lowland, Turns::All, 3.),
    tile("flowers", Terrain::Lowland, Turns::All, 1.5),
    tile("forest", Terrain::Lowland, Turns::All, 5.),
    tile("grove", Terrain::Lowland, Turns::All, 2.),
    tile("village", Terrain::Lowland, Turns::All, 0.6),
];
const JETTY: &str = "jetty";
const JETTY_WEIGHT: f32 = 0.2;

struct Sockets {
    deep_sea: Socket,
    shallow_sea: Socket,
    beach: Socket,
    lowland: Socket,
    highland: Socket,
    /// The side of a jetty where it starts.
    jetty_start: Socket,
    /// The side of a jetty where boats arrive.
    jetty_end: Socket,
    /// There is a single layer, so nothing is above or below a tile.
    nothing: Socket,
}

impl Sockets {
    /// Creates the sockets, and connects the terrains that can touch each other.
    fn new(collection: &mut SocketCollection) -> Self {
        let sockets = Self {
            deep_sea: collection.create(),
            shallow_sea: collection.create(),
            beach: collection.create(),
            lowland: collection.create(),
            highland: collection.create(),
            jetty_start: collection.create(),
            jetty_end: collection.create(),
            nothing: collection.create(),
        };
        let &Self {
            deep_sea,
            shallow_sea,
            beach,
            lowland,
            highland,
            jetty_start,
            jetty_end,
            nothing: _,
        } = &sockets;
        collection.add_connections([
            (deep_sea, vec![deep_sea, shallow_sea]),
            (shallow_sea, vec![shallow_sea, beach]),
            (beach, vec![beach, lowland]),
            (lowland, vec![lowland, highland]),
            (highland, vec![highland]),
            (jetty_start, vec![beach]),
            (jetty_end, vec![shallow_sea, deep_sea]),
        ]);
        sockets
    }

    fn of(&self, terrain: Terrain) -> SocketsHex3D {
        let side = match terrain {
            Terrain::DeepSea => self.deep_sea,
            Terrain::ShallowSea => self.shallow_sea,
            Terrain::Beach => self.beach,
            Terrain::Lowland => self.lowland,
            Terrain::Highland => self.highland,
        };
        SocketsHex3D::Simple {
            side0: side,
            side1: side,
            side2: side,
            side3: side,
            side4: side,
            side5: side,
            up: self.nothing,
            down: self.nothing,
        }
    }

    /// The model of the jetty starts at `Side0`.
    fn of_jetty(&self) -> SocketsHex3D {
        SocketsHex3D::Simple {
            side0: self.jetty_start,
            side1: self.shallow_sea,
            side2: self.shallow_sea,
            side3: self.jetty_end,
            side4: self.shallow_sea,
            side5: self.shallow_sea,
            up: self.nothing,
            down: self.nothing,
        }
    }
}

/// The models of the tiles, with their assets.
struct Tiles<'server> {
    asset_server: &'server AssetServer,
    sockets: Sockets,
    models: ModelCollection<Hex3D>,
    assets: ModelsAssets<Handle<WorldAsset>>,
}

impl Tiles<'_> {
    fn add(&mut self, tile: &Tile) -> ModelIndex {
        let sockets = self.sockets.of(tile.terrain);
        self.add_model(tile.name, sockets, tile.turns, tile.weight)
    }

    fn add_model(
        &mut self,
        name: &'static str,
        sockets: SocketsHex3D,
        turns: Turns,
        weight: f32,
    ) -> ModelIndex {
        use bevy_ghx_proc_gen::proc_gen::ghx_grid::rotation::Rotation;

        let rotation_count = match turns {
            Turns::None => 1,
            Turns::All => HexRotation::ALL.len(),
        };
        let model = self
            .models
            .create(sockets)
            .with_rotations(HexRotation::ALL.iter().copied().take(rotation_count))
            // Each rotation has this weight.
            .with_weight(weight / rotation_count as f32)
            .with_name(name)
            .index();
        let asset: Handle<WorldAsset> = self
            .asset_server
            .load(format!("hex_island/{name}.glb#Scene0"));
        self.assets.add_asset(model, asset);
        model
    }
}

fn is_on_edge(cell: GridPosition) -> bool {
    cell.x == 0 || cell.x == GRID_X - 1 || cell.z == 0 || cell.z == GRID_Z - 1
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
    let jetty_sockets = tiles.sockets.of_jetty();
    tiles.add_model(JETTY, jetty_sockets, Turns::All, JETTY_WEIGHT);
    let Tiles { models, assets, .. } = tiles;

    let grid = RegularGrid::new_hex_3d(GRID_X, 1, GRID_Z);
    // The sea is all around the map. A mountain and the hills around it make the island large.
    let cells = grid
        .indexes()
        .filter_map(|index| grid.pos_from_index(index));
    let edge = cells.filter(|&cell| is_on_edge(cell));
    let edge = edge.map(|cell| (cell, (sea, HexRotation::Rot0)));
    let middle = GridPosition::new(GRID_X / 2, 0, GRID_Z / 2);
    let directions = grid.coord_system().directions().iter();
    let hills =
        directions.filter_map(|&direction| grid.step_by(middle, direction, ISLAND_RADIUS as i32));
    let hills = hills.map(|cell| (cell, (hill, HexRotation::Rot0)));
    let mut gen_builder = GeneratorBuilder::new()
        .with_rules(RulesBuilder::new_hex_3d(models, collection).build()?)
        .with_grid(grid.clone())
        .with_max_retry_count(50)
        .with_initial_cells(edge)?
        .with_initial_cells(hills)?
        .with_initial_cells([(middle, (mountain, HexRotation::Rot0))])?;
    let observer = gen_builder.add_queued_observer();
    let generator = gen_builder.build()?;

    let layout = GridLayout::regular::<Hex3D>(TILE_WIDTH, TILE_HEIGHT, HexTop::Pointy);
    let cell_size = Vec3::from(layout.cell_size);
    commands.spawn((
        Transform::from_translation(-Vec3::from(layout.grid_size(&grid)) / 2.),
        grid,
        generator,
        observer,
        // We spawn assets with a scale of 0 since we animate their scale in the examples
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
            brightness: 330.,
            ..default()
        })
        .add_plugins((
            DefaultPlugins,
            FreeCameraPlugin,
            ProcGenExamplesPlugin::<Hex3D, Handle<WorldAsset>>::new(
                GENERATION_VIEW_MODE,
                Vec3::ONE,
            ),
        ))
        .add_systems(Startup, (setup_generator, setup_scene))
        .run();
}
