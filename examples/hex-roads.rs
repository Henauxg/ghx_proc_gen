//! Generates a network of roads on a hex grid, and prints it to the terminal.

use std::error::Error;

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::model::{ModelCollection, ModelInstance};
use ghx_proc_gen::generator::rules::RulesBuilder;
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsHex2D};
use ghx_proc_gen::ghx_grid::hex::rotation::HexRotation;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use ghx_proc_gen::ghx_grid::rotation::GridRotation;

fn main() -> Result<(), Box<dyn Error>> {
    let mut sockets = SocketCollection::new();
    let (grass, road) = (sockets.create(), sockets.create());
    sockets.add_connections([(grass, [grass]), (road, [road])]);

    let mut models = ModelCollection::new();
    let meadow = models
        .create(SocketsHex2D::Mono(grass))
        .with_weight(3.0)
        .index();
    // The sides follow each other counter-clockwise, and `side0` is on the right. This road goes
    // from the left to the right. Each rotation turns it by 60°, so it needs three of them.
    let straight = models
        .create(SocketsHex2D::Simple {
            side0: road,
            side1: grass,
            side2: grass,
            side3: road,
            side4: grass,
            side5: grass,
        })
        .with_rotations([HexRotation::Rot0, HexRotation::Rot60, HexRotation::Rot120])
        .with_weight(2.0)
        .index();
    models
        .create(SocketsHex2D::Simple {
            side0: road,
            side1: grass,
            side2: road,
            side3: grass,
            side4: grass,
            side5: grass,
        })
        .with_all_rotations();
    models
        .create(SocketsHex2D::Simple {
            side0: road,
            side1: grass,
            side2: road,
            side3: grass,
            side4: road,
            side5: grass,
        })
        .with_rotations([HexRotation::Rot0, HexRotation::Rot60])
        .with_weight(0.5);

    let rules = RulesBuilder::new_hex_2d(models, sockets).build()?;
    let mut generator = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(RegularGrid::new_hex_2d(30, 16))
        .build()?;
    let (_, roads) = generator.generate_grid()?;

    let icon = |tile: &ModelInstance| match tile.rotation {
        _ if tile.model_index == meadow => '.',
        GridRotation::Hex(HexRotation::Rot0) if tile.model_index == straight => '─',
        GridRotation::Hex(HexRotation::Rot60) if tile.model_index == straight => '╱',
        GridRotation::Hex(HexRotation::Rot120) if tile.model_index == straight => '╲',
        // A bend or a junction.
        _ => 'o',
    };
    // Row 0 is at the bottom. The odd rows are shifted by half a cell to the right, which is one
    // column here.
    let grid = roads.grid();
    for y in (0..grid.size_y()).rev() {
        if y % 2 == 1 {
            print!(" ");
        }
        for x in 0..grid.size_x() {
            let icon = roads.get((x, y)).map_or(' ', icon);
            print!("{icon} ");
        }
        println!();
    }
    Ok(())
}
