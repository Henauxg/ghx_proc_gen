//! Generates a chessboard, and prints it to the terminal.

use std::error::Error;

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::model::ModelCollection;
use ghx_proc_gen::generator::rules::RulesBuilder;
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

fn main() -> Result<(), Box<dyn Error>> {
    // The collection creates the sockets, and says which ones connect.
    let mut sockets = SocketCollection::new();
    let (white, black) = (sockets.create(), sockets.create());
    // A white socket only connects to a black one, and the other way around.
    sockets.add_connection(white, [black]);

    // A white tile has a white socket on each side, and a black tile has a black one.
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(white));
    let black_tile = models.create(SocketsCartesian2D::Mono(black)).clone();

    let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;
    let mut generator = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(RegularGrid::new_cartesian_2d(8, 8))
        // The bottom left tile of a chessboard is black.
        .with_initial_cells([((0, 0), black_tile)])?
        .build()?;

    // This generates the whole grid at once. `select_and_propagate` does it step by step, and an
    // observer receives each step.
    let (_, chessboard) = generator.generate_grid()?;

    // Row 0 is at the bottom.
    let grid = chessboard.grid();
    for y in (0..grid.size_y()).rev() {
        for x in 0..grid.size_x() {
            let icon = match chessboard.get((x, y)) {
                Some(tile) if tile.model_index.get() == 0 => "◻\u{FE0F} ",
                _ => "⬛",
            };
            print!("{icon}");
        }
        println!();
    }
    Ok(())
}
