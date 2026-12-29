//! Generates a terrain seen from above, and prints it to the terminal with one icon for each cell.

use std::error::Error;
use std::time::Duration;
use std::{io, thread};

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::cell_heuristic::CellSelectionHeuristic;
use ghx_proc_gen::generator::model::{ModelCollection, ModelInstance};
use ghx_proc_gen::generator::observer::QueuedStatefulObserver;
use ghx_proc_gen::generator::rules::RulesBuilder;
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
use ghx_proc_gen::generator::GenerationStatus;
use ghx_proc_gen::ghx_grid::cartesian::coordinates::Cartesian2D;
use ghx_proc_gen::ghx_grid::grid_data::GridData;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use tracing::Level;

/// When to print the grid.
#[derive(Clone, Copy)]
#[expect(dead_code, reason = "the example uses the one that VIEW_MODE names")]
enum ViewMode {
    /// After each step, then wait for this time.
    StepByStep(Duration),
    /// After each step, then wait for the Enter key.
    StepByStepPaused,
    /// Only at the end.
    Final,
}

/// Change it to see the steps of the generation.
const VIEW_MODE: ViewMode = ViewMode::Final;

fn main() -> Result<(), Box<dyn Error>> {
    // To see the traces of the generator, add `--features ghx_proc_gen/debug-traces` to the
    // command.
    tracing_subscriber::fmt()
        .with_max_level(Level::DEBUG)
        .init();

    let mut sockets = SocketCollection::new();
    let mountain = sockets.create();
    let forest = sockets.create();
    let meadow = sockets.create();
    let beach = sockets.create();
    let sea = sockets.create();
    let deep_sea = sockets.create();
    sockets.add_connections([
        (mountain, vec![mountain, forest]),
        (forest, vec![forest, meadow]),
        (meadow, vec![meadow, beach]),
        (beach, vec![beach, sea]),
        (sea, vec![sea]),
        (deep_sea, vec![sea]),
    ]);

    // There are two kinds of forests, so each one has half of the weight.
    let tiles = [
        ("🗻", mountain, 1.0),
        ("🌲", forest, 0.5),
        ("🌳", forest, 0.5),
        ("🟩", meadow, 1.0),
        ("🟨", beach, 1.0),
        ("🟦", sea, 1.0),
        ("🟦", deep_sea, 2.0),
    ];
    let mut models = ModelCollection::new();
    for (_, socket, weight) in tiles {
        models
            .create(SocketsCartesian2D::Mono(socket))
            .with_weight(weight);
    }
    let icons = tiles.map(|(icon, _, _)| icon);

    let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;
    let mut generator = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(RegularGrid::new_cartesian_2d(35, 12))
        .with_max_retry_count(10)
        .with_cell_heuristic(CellSelectionHeuristic::Random)
        .build()?;
    let mut observer = QueuedStatefulObserver::new(&mut generator);

    if let ViewMode::Final = VIEW_MODE {
        generator.generate()?;
        observer.dequeue_all();
        print_grid(observer.grid_data(), &icons);
        return Ok(());
    }
    while generator.select_and_propagate()? == GenerationStatus::Ongoing {
        observer.dequeue_all();
        print_grid(observer.grid_data(), &icons);
        match VIEW_MODE {
            ViewMode::StepByStep(delay) => thread::sleep(delay),
            ViewMode::StepByStepPaused => wait_for_enter()?,
            ViewMode::Final => {}
        }
    }
    observer.dequeue_all();
    print_grid(observer.grid_data(), &icons);
    Ok(())
}

fn print_grid(
    data: &GridData<Cartesian2D, Option<ModelInstance>, RegularGrid<Cartesian2D>>,
    icons: &[&str],
) {
    // Row 0 is at the bottom.
    for y in (0..data.grid().size_y()).rev() {
        for x in 0..data.grid().size_x() {
            let model = data.get((x, y)).copied().flatten();
            let icon = model
                .and_then(|model| icons.get(model.model_index.get()))
                .unwrap_or(&"❓");
            print!("{icon}");
        }
        println!();
    }
    println!();
}

fn wait_for_enter() -> io::Result<()> {
    use std::io::Write;

    print!("Press Enter to continue");
    io::stdout().flush()?;
    io::stdin().read_line(&mut String::new())?;
    Ok(())
}
