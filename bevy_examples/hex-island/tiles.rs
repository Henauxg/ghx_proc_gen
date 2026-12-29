//! The tiles of the islands: what they look like, and which ones can be beside each other.

use bevy::ecs::system::EntityCommands;
use bevy::prelude::*;

use bevy_ghx_proc_gen::assets::{ModelAsset, ModelsAssets};
use bevy_ghx_proc_gen::proc_gen::generator::model::{ModelCollection, ModelIndex};
use bevy_ghx_proc_gen::proc_gen::generator::socket::{Socket, SocketCollection, SocketsHex3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::Hex3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::rotation::HexRotation;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::position::GridDelta;

use crate::motion::{Floating, Spinning};

/// What a tile is made of. It says which tiles can be beside each other.
#[derive(Clone, Copy)]
enum Terrain {
    DeepSea,
    ShallowSea,
    /// A shallow sea where one side is a beach.
    Jetty,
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

/// What a part of a tile does.
#[derive(Clone, Copy)]
enum Motion {
    /// It goes up and down with the waves, and leans from side to side.
    Float,
    /// It leans from side to side beside a jetty.
    Moor,
    /// It turns, as the sails of a mill do.
    Spin,
}

/// A part of a tile that moves.
#[derive(Clone, Copy)]
struct MovingPart {
    /// The name of its file, without the extension.
    file: &'static str,
    /// Its height above the bottom of the tile.
    height: f32,
    motion: Motion,
}

pub struct Tile {
    /// The name of the file, without the extension.
    file: &'static str,
    moving_part: Option<MovingPart>,
    terrain: Terrain,
    turns: Turns,
    /// How often it is chosen, for all its rotations together.
    weight: f32,
}

impl Tile {
    const fn new(file: &'static str, terrain: Terrain, turns: Turns, weight: f32) -> Self {
        Self {
            file,
            moving_part: None,
            terrain,
            turns,
            weight,
        }
    }

    const fn with(self, file: &'static str, height: f32, motion: Motion) -> Self {
        let moving_part = Some(MovingPart {
            file,
            height,
            motion,
        });
        Self {
            moving_part,
            ..self
        }
    }

    fn name(&self) -> &'static str {
        self.moving_part.map_or(self.file, |part| part.file)
    }
}

const DEEP_WATER: &str = "deep_water";

pub const SEA_TILE: Tile = Tile::new(DEEP_WATER, Terrain::DeepSea, Turns::None, 14.);
pub const MOUNTAIN_TILE: Tile = Tile::new("mountain", Terrain::Highland, Turns::All, 1.5);
pub const HILL_TILE: Tile = Tile::new("hill", Terrain::Highland, Turns::All, 4.);
pub const OTHER_TILES: [Tile; 15] = [
    Tile::new("deep_water_waves", Terrain::DeepSea, Turns::None, 2.),
    Tile::new(DEEP_WATER, Terrain::DeepSea, Turns::All, 0.3).with("sail_boat", 0., Motion::Float),
    Tile::new("shallow_water", Terrain::ShallowSea, Turns::None, 1.),
    Tile::new("shallow_water_waves", Terrain::ShallowSea, Turns::None, 0.5),
    Tile::new("shallow_water_rocks", Terrain::ShallowSea, Turns::All, 0.12),
    Tile::new("reeds", Terrain::ShallowSea, Turns::All, 0.12),
    Tile::new("jetty", Terrain::Jetty, Turns::All, 0.2).with("jetty_boat", 0., Motion::Moor),
    Tile::new("beach", Terrain::Beach, Turns::None, 1.5),
    Tile::new("beach_palms", Terrain::Beach, Turns::All, 0.6),
    Tile::new("meadow", Terrain::Lowland, Turns::All, 2.),
    Tile::new("flowers", Terrain::Lowland, Turns::All, 1.),
    Tile::new("forest", Terrain::Lowland, Turns::All, 3.),
    Tile::new("grove", Terrain::Lowland, Turns::All, 1.5),
    Tile::new("village", Terrain::Lowland, Turns::All, 0.4),
    Tile::new("mill", Terrain::Lowland, Turns::All, 0.3).with("mill_sails", 0.59, Motion::Spin),
];

pub struct Sockets {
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
    pub fn new(collection: &mut SocketCollection) -> Self {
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
            Terrain::Jetty => return self.of_jetty(),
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

/// Loads a file of the folder `hex_island`. Its name has no extension.
pub fn load_model(asset_server: &AssetServer, file: &str) -> Handle<WorldAsset> {
    asset_server.load(format!("hex_island/{file}.glb#Scene0"))
}

/// The models of the tiles, with their assets.
pub struct Tiles<'server> {
    pub asset_server: &'server AssetServer,
    pub sockets: Sockets,
    pub models: ModelCollection<Hex3D>,
    pub assets: ModelsAssets<Handle<WorldAsset>>,
}

impl Tiles<'_> {
    pub fn add(&mut self, tile: &Tile) -> ModelIndex {
        use bevy_ghx_proc_gen::proc_gen::ghx_grid::rotation::Rotation;

        let rotation_count = match tile.turns {
            Turns::None => 1,
            Turns::All => HexRotation::ALL.len(),
        };
        let model = self
            .models
            .create(self.sockets.of(tile.terrain))
            .with_rotations(HexRotation::ALL.iter().copied().take(rotation_count))
            // Each rotation has this weight.
            .with_weight(tile.weight / rotation_count as f32)
            .with_name(tile.name())
            .index();
        let ground_commands: fn(&mut EntityCommands) = match tile.terrain {
            Terrain::DeepSea => |commands| {
                commands.insert(Floating::sea());
            },
            _ => |_| {},
        };
        self.add_asset(model, tile.file, 0., ground_commands);
        if let Some(part) = tile.moving_part {
            let part_commands: fn(&mut EntityCommands) = match part.motion {
                Motion::Float => |commands| {
                    commands.insert(Floating::boat());
                },
                Motion::Moor => |commands| {
                    commands.insert(Floating::moored_boat());
                },
                Motion::Spin => |commands| {
                    commands.insert(Spinning);
                },
            };
            self.add_asset(model, part.file, part.height, part_commands);
        }
        model
    }

    fn add_asset(
        &mut self,
        model: ModelIndex,
        file: &'static str,
        height: f32,
        spawn_commands: fn(&mut EntityCommands),
    ) {
        let asset = ModelAsset {
            assets_bundle: load_model(self.asset_server, file),
            spawn_commands,
            grid_offset: GridDelta::default(),
            world_offset: Vec3::Y * height,
        };
        self.assets.add(model, asset);
    }
}
