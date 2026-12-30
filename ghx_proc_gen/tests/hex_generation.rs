//! Generates hex grids, and checks each edge of the result against the table of the tiles.
#![cfg(test)]

use std::array;
use std::sync::Arc;

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::cell_heuristic::CellSelectionHeuristic;
use ghx_proc_gen::generator::model::{
    Model, ModelCollection, ModelIndex, ModelInstance, ModelTemplate, ModelVariantIndex,
};
use ghx_proc_gen::generator::rules::{Rules, RulesBuilder};
use ghx_proc_gen::generator::socket::{
    Socket, SocketCollection, SocketsCartesian2D, SocketsHex2D, SocketsHex3D,
};
use ghx_proc_gen::generator::{Generator, RngMode};
use ghx_proc_gen::ghx_grid::cartesian::rotation::CartesianRotation;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::grid_data::GridData;
use ghx_proc_gen::ghx_grid::hex::coordinates::{Hex2D, Hex3D};
use ghx_proc_gen::ghx_grid::hex::rotation::HexRotation;
use ghx_proc_gen::ghx_grid::position::CellPosition;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use ghx_proc_gen::ghx_grid::rotation::{GridRotation, Rotation};
use ghx_proc_gen::{CellSetError, RulesBuilderError};

const HEURISTICS: [CellSelectionHeuristic; 3] = [
    CellSelectionHeuristic::MinimumRemainingValue,
    CellSelectionHeuristic::MinimumEntropy,
    CellSelectionHeuristic::Random,
];

// The sockets of the 2D tiles.
const FIELD: usize = 0;
const RIVER: usize = 1;
const SEA: usize = 2;

/// The sides 0 to 5 of each 2D tile. Every tile has all rotations.
const TILES_2D: [[usize; 6]; 5] = [
    [FIELD; 6],
    [RIVER, FIELD, FIELD, RIVER, FIELD, FIELD],
    [RIVER, FIELD, RIVER, FIELD, FIELD, FIELD],
    [SEA, SEA, SEA, FIELD, RIVER, FIELD],
    [SEA; 6],
];
const CONNECTIONS_2D: [(usize, usize); 4] =
    [(FIELD, FIELD), (RIVER, RIVER), (SEA, SEA), (SEA, RIVER)];

// The sockets of the 3D tiles.
const AIR: usize = 0;
const WALL: usize = 1;
const DOOR: usize = 2;
const BASE_TOP: usize = 3;
const STAIRS_BOTTOM: usize = 4;
const STAIRS_TOP: usize = 5;
const ROOF_BOTTOM: usize = 6;

/// The sides 0 to 5, the top and the bottom of each 3D tile. Every tile has all rotations.
const TILES_3D: [[usize; 8]; 4] = [
    [AIR; 8],
    [DOOR, WALL, WALL, WALL, AIR, WALL, BASE_TOP, AIR],
    [WALL, AIR, WALL, WALL, DOOR, WALL, STAIRS_TOP, STAIRS_BOTTOM],
    [AIR, AIR, WALL, AIR, AIR, AIR, AIR, ROOF_BOTTOM],
];
const CONNECTIONS_3D: [(usize, usize); 3] = [(AIR, AIR), (AIR, WALL), (AIR, DOOR)];
/// The sockets on the rotation axis: the first one is turned by one of these numbers of steps more
/// than the second one.
const TURNED_CONNECTIONS_3D: [(usize, usize, &[usize]); 5] = [
    (AIR, AIR, &[0, 1, 2, 3, 4, 5]),
    (STAIRS_BOTTOM, BASE_TOP, &[0, 3]),
    // The stairs go up counter-clockwise.
    (STAIRS_BOTTOM, STAIRS_TOP, &[1]),
    (ROOF_BOTTOM, STAIRS_TOP, &[2]),
    (ROOF_BOTTOM, BASE_TOP, &[0, 1, 2, 3, 4, 5]),
];

fn create_sockets<const N: usize>() -> (SocketCollection, [Socket; N]) {
    let mut collection = SocketCollection::new();
    let sockets = array::from_fn(|_| collection.create());
    (collection, sockets)
}

fn tile_2d(tile: [usize; 6], sockets: &[Socket]) -> ModelTemplate<Hex2D> {
    let [side0, side1, side2, side3, side4, side5] = tile.map(|socket| sockets[socket]);
    SocketsHex2D::Simple {
        side0,
        side1,
        side2,
        side3,
        side4,
        side5,
    }
    .into_template()
}

fn tile_3d(tile: [usize; 8], sockets: &[Socket]) -> ModelTemplate<Hex3D> {
    let [side0, side1, side2, side3, side4, side5, up, down] = tile.map(|socket| sockets[socket]);
    SocketsHex3D::Simple {
        side0,
        side1,
        side2,
        side3,
        side4,
        side5,
        up,
        down,
    }
    .into_template()
}

fn rules_2d() -> Rules<Hex2D> {
    let (mut collection, sockets) = create_sockets::<3>();
    for (from, to) in CONNECTIONS_2D {
        collection.add_connection(sockets[from], [sockets[to]]);
    }
    let mut models = ModelCollection::new();
    for tile in TILES_2D {
        models.create(tile_2d(tile, &sockets)).with_all_rotations();
    }
    RulesBuilder::new_hex_2d(models, collection)
        .build()
        .unwrap()
}

fn models_3d() -> (SocketCollection, ModelCollection<Hex3D>, [Socket; 7]) {
    let (mut collection, sockets) = create_sockets::<7>();
    for (from, to) in CONNECTIONS_3D {
        collection.add_connection(sockets[from], [sockets[to]]);
    }
    for (from, to, steps) in TURNED_CONNECTIONS_3D {
        if steps.len() == HexRotation::ALL.len() {
            collection.add_rotated_connection(sockets[from], [sockets[to]]);
        } else {
            let rotations: Vec<HexRotation> =
                steps.iter().map(|&steps| HexRotation::ALL[steps]).collect();
            collection.add_constrained_rotated_connection(sockets[from], rotations, [sockets[to]]);
        }
    }
    let mut models = ModelCollection::new();
    for tile in TILES_3D {
        models.create(tile_3d(tile, &sockets)).with_all_rotations();
    }
    (collection, models, sockets)
}

fn rules_3d() -> Rules<Hex3D> {
    let (collection, models, _) = models_3d();
    RulesBuilder::new_hex_3d(models, collection)
        .build()
        .unwrap()
}

fn steps(instance: &ModelInstance) -> usize {
    match instance.rotation {
        GridRotation::Hex(rotation) => rotation.index().get(),
        GridRotation::Square(rotation) => panic!("{rotation:?} on a hex grid"),
    }
}

/// Returns the socket on a side of a tile. A tile that is turned by one step has its side 0 where
/// the side 1 was.
fn side<const N: usize>(tiles: &[[usize; N]], instance: &ModelInstance, side: usize) -> usize {
    tiles[instance.model_index.get()][(side + 6 - steps(instance)) % 6]
}

fn are_connected(connections: &[(usize, usize)], a: usize, b: usize) -> bool {
    connections.contains(&(a, b)) || connections.contains(&(b, a))
}

/// Generates a grid with each heuristic and several seeds, and calls `check` with each cell, a
/// direction and the neighbour in this direction. Every tile must be used at least once.
fn check_generations<C: CoordinateSystem>(
    grid: &RegularGrid<C>,
    rules: impl Fn() -> Rules<C>,
    check: impl Fn(&ModelInstance, usize, &ModelInstance),
) {
    for heuristic in HEURISTICS {
        let mut used = vec![false; rules().original_models_count()];
        for seed in 0..5 {
            let mut generator: Generator<C> = GeneratorBuilder::new()
                .with_rules(rules())
                .with_grid(grid.clone())
                .with_cell_heuristic(heuristic)
                .with_rng(RngMode::Seeded(seed))
                .with_max_retry_count(500)
                .build()
                .unwrap();
            let (_, data): (_, GridData<C, ModelInstance, _>) = generator.generate_grid().unwrap();
            let mut neighbours = vec![None; grid.directions_count()];
            for index in grid.indexes() {
                used[data[index].model_index.get()] = true;
                grid.neighbours_by_direction(index, &mut neighbours);
                for (direction, &neighbour) in neighbours.iter().enumerate() {
                    if let Some(neighbour) = neighbour {
                        check(&data[index], direction, &data[neighbour]);
                    }
                }
            }
        }
        assert_eq!(used, vec![true; used.len()], "{heuristic:?}, {grid}");
    }
}

#[test]
fn the_edges_of_2d_tiles_connect() {
    let grid = RegularGrid::new_hex_2d(7, 6);
    let grids = [
        RegularGrid::new_hex_2d(6, 5),
        grid.clone().looping_x(),
        grid.clone().looping_y().unwrap(),
        grid.looping_x().looping_y().unwrap(),
    ];
    for grid in grids {
        check_generations(&grid, rules_2d, |tile, direction, neighbour| {
            let socket = side(&TILES_2D, tile, direction);
            let facing_socket = side(&TILES_2D, neighbour, direction + 3);
            assert!(
                are_connected(&CONNECTIONS_2D, socket, facing_socket),
                "{tile} and {neighbour} on side {direction} of {grid}"
            );
        });
    }
}

#[test]
fn the_edges_of_3d_tiles_connect() {
    const UP: usize = 6;
    const DOWN: usize = 7;
    let grid = RegularGrid::new_hex_3d(4, 5, 4);
    let grids = [
        RegularGrid::new_hex_3d(4, 5, 3),
        grid.clone().looping_x().looping_z().unwrap(),
        grid.looping_y(),
    ];
    for grid in grids {
        check_generations(&grid, rules_3d, |tile, direction, neighbour| {
            let connected = match direction {
                UP | DOWN => {
                    let (lower, upper) = if direction == UP {
                        (tile, neighbour)
                    } else {
                        (neighbour, tile)
                    };
                    let top = TILES_3D[lower.model_index.get()][UP];
                    let bottom = TILES_3D[upper.model_index.get()][DOWN];
                    let turn = (steps(upper) + 6 - steps(lower)) % 6;
                    TURNED_CONNECTIONS_3D.iter().any(|&(from, to, turns)| {
                        (from, to) == (bottom, top) && turns.contains(&turn)
                    })
                }
                _ => {
                    let socket = side(&TILES_3D, tile, direction);
                    let facing_socket = side(&TILES_3D, neighbour, direction + 3);
                    are_connected(&CONNECTIONS_3D, socket, facing_socket)
                }
            };
            assert!(
                connected,
                "{tile} and {neighbour} on side {direction} of {grid}"
            );
        });
    }
}

/// The rules allow exactly the pairs of tiles that the table allows, and not only a part of them.
#[test]
fn every_pair_that_connects_is_allowed() {
    let grid = RegularGrid::new_hex_2d(3, 3);
    let centre = grid.index_from_coords(1, 1, 0).unwrap();
    let mut neighbours = vec![None; grid.directions_count()];
    grid.neighbours_by_direction(centre, &mut neighbours);
    for (model, tile) in TILES_2D.iter().enumerate() {
        let model = ModelIndex::new(model);
        for &rotation in HexRotation::ALL {
            let builder = GeneratorBuilder::new()
                .with_rules(rules_2d())
                .with_grid(grid.clone())
                .with_initial_cells([(centre, (model, rotation))])
                .unwrap();
            let generator = builder.build().unwrap();
            for (direction, neighbour) in neighbours.iter().enumerate() {
                let socket = tile[(direction + 6 - rotation.index().get()) % 6];
                let candidates = (0..TILES_2D.len()).flat_map(|model_index| {
                    HexRotation::ALL
                        .iter()
                        .map(move |&rotation| (model_index, rotation))
                });
                let expected: Vec<_> = candidates
                    .filter(|&(model_index, rotation)| {
                        let facing =
                            TILES_2D[model_index][(direction + 9 - rotation.index().get()) % 6];
                        are_connected(&CONNECTIONS_2D, socket, facing)
                    })
                    .map(|(model_index, rotation)| {
                        (ModelIndex::new(model_index), GridRotation::from(rotation))
                    })
                    .collect();
                let allowed: Vec<_> = generator
                    .models_on(neighbour.unwrap())
                    .map(|instance| (instance.model_index, instance.rotation))
                    .collect();
                assert_eq!(
                    allowed, expected,
                    "beside {model} {rotation:?}, side {direction}"
                );
            }
        }
    }
}

#[test]
fn a_turned_template_is_like_a_turned_model() {
    let (collection, mut models, sockets) = models_3d();
    let stairs = tile_3d(TILES_3D[2], &sockets);
    let turned_model = models
        .create(stairs.clone())
        .with_rotation(HexRotation::Rot120)
        .clone();
    let turned_template = models.create(stairs.rotated(HexRotation::Rot120)).clone();
    let rules = Arc::new(
        RulesBuilder::new_hex_3d(models, collection)
            .build()
            .unwrap(),
    );

    let grid = RegularGrid::new_hex_3d(3, 3, 3);
    let centre = CellPosition::new(1, 1, 1);
    let models_around = |model: Model<Hex3D>| -> Vec<Vec<ModelInstance>> {
        let generator = GeneratorBuilder::new()
            .with_shared_rules(Arc::clone(&rules))
            .with_grid(grid.clone())
            .with_initial_cells([(centre, model)])
            .unwrap()
            .build()
            .unwrap();
        let neighbours = grid.neighbours(grid.index_from_pos(centre).unwrap());
        neighbours
            .map(|neighbour| generator.models_on(neighbour).collect())
            .collect()
    };
    let expected = models_around(turned_model);
    assert_eq!(expected.len(), 8);
    assert_eq!(models_around(turned_template), expected);
}

#[test]
fn rotations_of_another_grid_are_refused() {
    let (mut collection, [socket]) = create_sockets::<1>();
    collection.add_constrained_rotated_connection(socket, [HexRotation::Rot0], [socket]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(socket));
    let result = RulesBuilder::new_cartesian_2d(models, collection).build();
    let rotation = GridRotation::Hex(HexRotation::Rot0);
    assert_eq!(
        result.err(),
        Some(RulesBuilderError::InvalidRotation(rotation))
    );

    let rules = rules_2d();
    let model_index = ModelIndex::new(1);
    assert_eq!(
        rules.variant_index(model_index, HexRotation::Rot60),
        Some(ModelVariantIndex::new(7))
    );
    assert_eq!(
        rules.variant_index(model_index, CartesianRotation::Rot0),
        None
    );
    let builder = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(RegularGrid::new_hex_2d(2, 2))
        .with_initial_cells([((0, 0), (model_index, CartesianRotation::Rot90))]);
    let rotation = GridRotation::Square(CartesianRotation::Rot90);
    let expected = CellSetError::InvalidModelRef {
        model_index,
        rotation,
    };
    assert_eq!(builder.err(), Some(expected.into()));
}
