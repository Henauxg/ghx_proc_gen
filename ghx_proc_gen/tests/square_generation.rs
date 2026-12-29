//! Compares the output of fixed seeds on square grids with the output that `tests/snapshots`
//! stores.
//!
//! If a change of the output is intended, run the tests with `UPDATE_SNAPSHOTS=1`, then read the
//! difference before you commit it.
#![cfg(test)]

use std::f32::consts::FRAC_PI_2;
use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::cell_heuristic::CellSelectionHeuristic;
use ghx_proc_gen::generator::model::{ModelCollection, ModelIndex, ModelInstance};
use ghx_proc_gen::generator::observer::{GenerationUpdate, QueuedObserver};
use ghx_proc_gen::generator::rules::{Rules, RulesBuilder};
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D, SocketsCartesian3D};
use ghx_proc_gen::generator::{GeneratedCell, GenerationStatus, Generator, Persistence, RngMode};
use ghx_proc_gen::ghx_grid::cartesian::coordinates::{
    Cartesian2D, Cartesian3D, CartesianCoordinates,
};
use ghx_proc_gen::ghx_grid::cartesian::direction::CartesianDirection;
use ghx_proc_gen::ghx_grid::cartesian::rotation::CartesianRotation;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

const HEURISTICS: [CellSelectionHeuristic; 3] = [
    CellSelectionHeuristic::MinimumRemainingValue,
    CellSelectionHeuristic::MinimumEntropy,
    CellSelectionHeuristic::Random,
];

#[track_caller]
fn assert_snapshot(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(format!("{name}.txt"));
    if env::var_os("UPDATE_SNAPSHOTS").is_some() {
        fs::write(&path, actual).unwrap();
    }
    let expected = fs::read_to_string(&path).unwrap();
    // Git can change the line endings of the file.
    let expected: Vec<&str> = expected.lines().collect();
    let actual: Vec<&str> = actual.lines().collect();
    assert_eq!(
        actual,
        expected,
        "the output differs from {}",
        path.display()
    );
}

/// Writes the index of the model, then its rotation as a number of quarter turns.
fn instance_text(instance: &ModelInstance) -> String {
    let quarter_turns = instance.rotation.rad() / FRAC_PI_2;
    format!("{}r{quarter_turns:.0}", instance.model_index)
}

/// Generates the whole grid. Writes the number of tries, the seed that succeeded, and one line for
/// each row of cells.
fn write_generation<C: CartesianCoordinates>(
    text: &mut String,
    title: &str,
    generator: &mut Generator<C, RegularGrid<C>>,
) {
    writeln!(text, "# {title}").unwrap();
    match generator.generate_grid() {
        Ok((info, data)) => {
            let (tries, seed) = (info.try_count, generator.seed());
            writeln!(text, "tries: {tries}, seed: {seed}").unwrap();
            let instances: Vec<String> = data.iter().map(instance_text).collect();
            let row_length = usize::try_from(data.grid().size_x()).unwrap();
            for row in instances.chunks(row_length) {
                writeln!(text, "{}", row.join(" ")).unwrap();
            }
        }
        Err(error) => {
            let (cell, seed) = (error.cell_index, generator.seed());
            writeln!(text, "failed on cell {cell}, seed: {seed}").unwrap();
        }
    }
}

/// Writes the cells in the order in which they were generated.
fn write_steps(text: &mut String, title: &str, generated: &[GeneratedCell]) {
    let steps: Vec<String> = generated
        .iter()
        .map(|step| {
            format!(
                "{}:{}",
                step.cell_index,
                instance_text(&step.model_instance)
            )
        })
        .collect();
    writeln!(text, "{title}: {}", steps.join(" ")).unwrap();
}

/// Bands of terrain, where each one only touches the next ones.
fn terrain_rules() -> Rules<Cartesian2D> {
    let mut sockets = SocketCollection::new();
    let mountain = sockets.create();
    let forest = sockets.create();
    let meadow = sockets.create();
    let sea = sockets.create();
    let deep_sea = sockets.create();
    sockets.add_connections(vec![
        (mountain, vec![mountain, forest]),
        (forest, vec![forest, meadow]),
        (meadow, vec![meadow, sea]),
        (sea, vec![sea]),
        (deep_sea, vec![sea, deep_sea]),
    ]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(mountain));
    models
        .create(SocketsCartesian2D::Mono(forest))
        .with_weight(0.5);
    models
        .create(SocketsCartesian2D::Mono(forest))
        .with_weight(0.25);
    models.create(SocketsCartesian2D::Mono(meadow));
    models.create(SocketsCartesian2D::Mono(sea));
    models
        .create(SocketsCartesian2D::Mono(deep_sea))
        .with_weight(2.0);
    RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap()
}

/// Pipes that turn, so that most models have several rotations.
fn pipe_rules() -> Rules<Cartesian2D> {
    let mut sockets = SocketCollection::new();
    let (open, closed, valve) = (sockets.create(), sockets.create(), sockets.create());
    sockets.add_connection(open, vec![open, valve]);
    sockets.add_connection(closed, vec![closed]);
    let mut models = ModelCollection::new();
    models
        .create(SocketsCartesian2D::Mono(closed))
        .with_weight(0.7);
    let straight = SocketsCartesian2D::Simple {
        x_pos: open,
        x_neg: open,
        y_pos: closed,
        y_neg: closed,
    }
    .into_template();
    models.create(straight.clone()).with_weight(1.5);
    models
        .create(straight.rotated(CartesianRotation::Rot90))
        .with_weight(0.4);
    let corner = SocketsCartesian2D::Simple {
        x_pos: open,
        x_neg: closed,
        y_pos: open,
        y_neg: closed,
    };
    models.create(corner).with_all_rotations();
    let end = SocketsCartesian2D::Multiple {
        x_pos: vec![open, valve],
        x_neg: vec![closed],
        y_pos: vec![closed],
        y_neg: vec![closed],
    };
    models
        .create(end)
        .with_rotations([CartesianRotation::Rot90, CartesianRotation::Rot270])
        .with_additional_rotation(CartesianRotation::Rot180);
    RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap()
}

/// Towers of turning blocks, with every kind of connection on the rotation axis.
fn tower_rules(rotation_axis: CartesianDirection) -> Rules<Cartesian3D> {
    let mut sockets = SocketCollection::new();
    let air = sockets.create();
    let (wall, door) = (sockets.create(), sockets.create());
    let (base_top, floor_bottom, floor_top) =
        (sockets.create(), sockets.create(), sockets.create());
    let (roof_bottom, stairs_bottom, stairs_top) =
        (sockets.create(), sockets.create(), sockets.create());
    sockets
        .add_connections(vec![(air, vec![air, wall]), (door, vec![door, air])])
        .add_rotated_connection(base_top, vec![floor_bottom, roof_bottom])
        .add_constrained_rotated_connection(
            floor_top,
            vec![CartesianRotation::Rot0, CartesianRotation::Rot180],
            vec![floor_bottom, roof_bottom],
        )
        .add_constrained_rotated_connection(
            stairs_bottom,
            vec![CartesianRotation::Rot90],
            vec![floor_top, stairs_top],
        )
        .add_rotated_connections(vec![(stairs_top, vec![roof_bottom]), (air, vec![air])]);
    let mut models = ModelCollection::new();
    models
        .create(SocketsCartesian3D::Mono(air))
        .with_weight(3.0);
    let base = SocketsCartesian3D::Simple {
        x_pos: wall,
        x_neg: wall,
        z_pos: door,
        z_neg: wall,
        y_pos: base_top,
        y_neg: air,
    };
    models.create(base).with_all_rotations();
    let floor = SocketsCartesian3D::Multiple {
        x_pos: vec![wall],
        x_neg: vec![door, wall],
        z_pos: vec![wall],
        z_neg: vec![wall],
        y_pos: vec![floor_top],
        y_neg: vec![floor_bottom],
    }
    .into_template()
    .with_rotation(CartesianRotation::Rot90)
    .with_additional_rotations([CartesianRotation::Rot0, CartesianRotation::Rot270]);
    models.create(floor).with_weight(2.0);
    let stairs = SocketsCartesian3D::Simple {
        x_pos: wall,
        x_neg: wall,
        z_pos: wall,
        z_neg: door,
        y_pos: stairs_top,
        y_neg: stairs_bottom,
    }
    .into_template()
    .with_all_rotations();
    models.create(stairs.rotated_around(rotation_axis, CartesianRotation::Rot180));
    let roof = SocketsCartesian3D::Simple {
        x_pos: air,
        x_neg: air,
        z_pos: air,
        z_neg: wall,
        y_pos: air,
        y_neg: roof_bottom,
    };
    models.create(roof).with_all_rotations();
    RulesBuilder::new_cartesian_3d(models, sockets)
        .with_rotation_axis(rotation_axis)
        .build()
        .unwrap()
}

#[test]
fn chessboard_with_an_initial_cell() {
    let mut sockets = SocketCollection::new();
    let (white, black) = (sockets.create(), sockets.create());
    sockets.add_connection(white, vec![black]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(white));
    let black_model = models.create(SocketsCartesian2D::Mono(black)).clone();
    let rules = RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap();

    let mut generator = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(RegularGrid::new_cartesian_2d(6, 5))
        .with_rng(RngMode::Seeded(1))
        .with_initial_cells(vec![((0, 0), black_model)])
        .unwrap()
        .build()
        .unwrap();
    let mut text = String::new();
    write_generation(&mut text, "chessboard", &mut generator);
    assert_snapshot("chessboard", &text);
}

#[test]
fn terrain() {
    let mut text = String::new();
    let grid = RegularGrid::new_cartesian_2d(12, 7);
    let looping_grid = grid.clone().looping_x().looping_y();
    for heuristic in HEURISTICS {
        for (looping, grid) in [("false", &grid), ("true", &looping_grid)] {
            for seed in [1, 2] {
                let mut generator = GeneratorBuilder::new()
                    .with_rules(terrain_rules())
                    .with_grid(grid.clone())
                    .with_rng(RngMode::Seeded(seed))
                    .with_cell_heuristic(heuristic)
                    .build()
                    .unwrap();
                let title = format!("{heuristic:?}, looping: {looping}, seed: {seed}");
                write_generation(&mut text, &title, &mut generator);
            }
        }
    }
    assert_snapshot("terrain", &text);
}

#[test]
fn pipes() {
    let mut text = String::new();
    let grid = RegularGrid::new_cartesian_2d(9, 6);
    let looping_x = grid.clone().looping_x();
    let looping_xy = looping_x.clone().looping_y();
    for heuristic in HEURISTICS {
        for (looping, grid) in [
            ("false false", &grid),
            ("true false", &looping_x),
            ("true true", &looping_xy),
        ] {
            let mut generator = GeneratorBuilder::new()
                .with_rules(pipe_rules())
                .with_grid(grid.clone())
                .with_rng(RngMode::Seeded(3))
                .with_cell_heuristic(heuristic)
                .build()
                .unwrap();
            let title = format!("{heuristic:?}, looping: {looping}");
            // The second generation starts from the next seed.
            write_generation(&mut text, &title, &mut generator);
            write_generation(&mut text, &format!("{title}, again"), &mut generator);
        }
    }
    assert_snapshot("pipes", &text);
}

#[test]
fn towers() {
    let mut text = String::new();
    let grid = RegularGrid::new_cartesian_3d(5, 4, 4);
    let looping_grid = grid.clone().looping_z();
    for rotation_axis in [
        CartesianDirection::YForward,
        CartesianDirection::YBackward,
        CartesianDirection::XForward,
        CartesianDirection::ZForward,
    ] {
        for heuristic in HEURISTICS {
            for (looping, grid) in [("false", &grid), ("true", &looping_grid)] {
                let mut generator = GeneratorBuilder::new()
                    .with_rules(tower_rules(rotation_axis))
                    .with_grid(grid.clone())
                    .with_rng(RngMode::Seeded(4))
                    .with_max_retry_count(20)
                    .with_cell_heuristic(heuristic)
                    .build()
                    .unwrap();
                let title = format!("{rotation_axis:?}, {heuristic:?}, looping: {looping}");
                write_generation(&mut text, &title, &mut generator);
            }
        }
    }
    assert_snapshot("towers", &text);
}

/// Three colours, where neighbours have different ones. A cell with a neighbour of each colour is a
/// contradiction.
#[test]
fn retries_and_failures() {
    let mut text = String::new();
    for heuristic in HEURISTICS {
        let mut sockets = SocketCollection::new();
        let (red, green, blue) = (sockets.create(), sockets.create(), sockets.create());
        sockets.add_connections(vec![(red, vec![green, blue]), (green, vec![blue])]);
        let mut models = ModelCollection::new();
        for (color, weight) in [(red, 1.0), (green, 2.0), (blue, 3.0)] {
            models
                .create(SocketsCartesian2D::Mono(color))
                .with_weight(weight);
        }
        let rules = RulesBuilder::new_cartesian_2d(models, sockets)
            .build()
            .unwrap();
        let mut generator = GeneratorBuilder::new()
            .with_rules(rules)
            .with_grid(
                RegularGrid::new_cartesian_2d(15, 11)
                    .looping_x()
                    .looping_y(),
            )
            .with_rng(RngMode::Seeded(6))
            .with_max_retry_count(4)
            .with_cell_heuristic(heuristic)
            .build()
            .unwrap();
        for attempt in 0..5 {
            let title = format!("{heuristic:?}, {attempt}");
            write_generation(&mut text, &title, &mut generator);
        }
    }
    assert_snapshot("retries", &text);
}

#[test]
fn step_by_step() {
    let corner = ModelIndex::new(3);
    let mut text = String::new();
    let (mut generator, initial) = GeneratorBuilder::new()
        .with_rules(pipe_rules())
        .with_grid(RegularGrid::new_cartesian_2d(5, 4))
        .with_rng(RngMode::Seeded(5))
        .with_initial_cells(vec![((0, 0), (corner, CartesianRotation::Rot0))])
        .unwrap()
        .build_collected()
        .unwrap();
    write_steps(&mut text, "built", &initial);
    let mut observer = QueuedObserver::new(&mut generator);

    let (_, forced) = generator
        .set_and_propagate_collected(
            (2, 2),
            (corner, CartesianRotation::Rot180),
            Persistence::EveryGeneration,
        )
        .unwrap();
    write_steps(&mut text, "set", &forced);
    let (_, restarted) = generator.reinitialize_collected();
    write_steps(&mut text, "restarted", &restarted);
    loop {
        match generator.select_and_propagate_collected() {
            Ok((status, generated)) => {
                write_steps(&mut text, "step", &generated);
                if status == GenerationStatus::Done {
                    break;
                }
            }
            Err(error) => {
                writeln!(text, "failed on cell {}", error.cell_index).unwrap();
                break;
            }
        }
    }

    writeln!(text, "# Seen by the observer").unwrap();
    for update in observer.dequeue_all() {
        match update {
            GenerationUpdate::Generated(step) => write_steps(&mut text, "cell", &[step]),
            GenerationUpdate::Reinitializing(seed) => writeln!(text, "seed: {seed}").unwrap(),
            GenerationUpdate::Failed(cell) => writeln!(text, "failed on cell {cell}").unwrap(),
        }
    }
    assert_snapshot("steps", &text);
}

/// The order of the generated cells depends on the order of the connections on the rotation axis.
#[test]
fn towers_step_by_step() {
    let mut text = String::new();
    let [remaining, entropy, random] = HEURISTICS;
    for (heuristic, seed) in [(remaining, 72), (entropy, 31), (random, 188)] {
        let mut generator = GeneratorBuilder::new()
            .with_rules(tower_rules(CartesianDirection::YForward))
            .with_grid(RegularGrid::new_cartesian_3d(4, 4, 3))
            .with_rng(RngMode::Seeded(seed))
            .with_cell_heuristic(heuristic)
            .build()
            .unwrap();
        writeln!(text, "# {heuristic:?}, seed: {seed}").unwrap();
        loop {
            match generator.select_and_propagate_collected() {
                Ok((status, generated)) => {
                    write_steps(&mut text, "step", &generated);
                    if status == GenerationStatus::Done {
                        break;
                    }
                }
                Err(error) => {
                    writeln!(text, "failed on cell {}", error.cell_index).unwrap();
                    break;
                }
            }
        }
    }
    assert_snapshot("tower_steps", &text);
}
