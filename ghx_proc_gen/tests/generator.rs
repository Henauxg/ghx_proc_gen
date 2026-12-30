//! What a generator does with unusual input and states.
#![cfg(test)]

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::cell_heuristic::CellSelectionHeuristic;
use ghx_proc_gen::generator::model::{
    ModelCollection, ModelIndex, ModelInstance, ModelVariantIndex,
};
use ghx_proc_gen::generator::observer::GenerationUpdate;
use ghx_proc_gen::generator::rules::{Rules, RulesBuilder};
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
use ghx_proc_gen::generator::{GenerationStatus, Generator, Persistence, RngMode};
use ghx_proc_gen::ghx_grid::cartesian::coordinates::Cartesian2D;
use ghx_proc_gen::ghx_grid::cartesian::rotation::CartesianRotation;
use ghx_proc_gen::ghx_grid::grid::CellIndex;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use ghx_proc_gen::{CellSetError, GeneratorBuilderError};

type SquareGenerator = Generator<Cartesian2D>;

const FIRST_CELL: CellIndex = CellIndex::new(0);

/// One model for each weight. Every model can touch every model.
fn free_rules(weights: &[f32]) -> Rules<Cartesian2D> {
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, vec![socket]);
    let mut models = ModelCollection::new();
    for &weight in weights {
        models
            .create(SocketsCartesian2D::Mono(socket))
            .with_weight(weight);
    }
    RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap()
}

/// Two models that only touch each other.
fn chess_rules() -> Rules<Cartesian2D> {
    let mut sockets = SocketCollection::new();
    let (white, black) = (sockets.create(), sockets.create());
    sockets.add_connection(white, vec![black]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(white));
    models.create(SocketsCartesian2D::Mono(black));
    RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap()
}

/// Returns the variant of an instance. The models of these tests do not turn, so a variant has the
/// index of its model.
fn variant(instance: &ModelInstance) -> ModelVariantIndex {
    ModelVariantIndex::new(instance.model_index.get())
}

fn generator(
    rules: Rules<Cartesian2D>,
    size: u32,
    heuristic: CellSelectionHeuristic,
) -> SquareGenerator {
    GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(RegularGrid::new_cartesian_2d(size, size))
        .with_cell_heuristic(heuristic)
        .with_rng(RngMode::Seeded(1))
        .build()
        .unwrap()
}

#[test]
fn a_finished_generation_is_done() {
    let mut generator = generator(
        free_rules(&[1.0, 1.0]),
        3,
        CellSelectionHeuristic::MinimumRemainingValue,
    );
    assert_eq!(generator.cells_left(), 9);
    generator.generate().unwrap();
    assert_eq!(generator.cells_left(), 0);
    assert!(generator.to_grid_data().is_some());

    let first_seed = generator.seed();
    generator.generate().unwrap();
    assert_ne!(
        generator.seed(),
        first_seed,
        "a second call generates another grid"
    );
}

#[test]
fn a_single_model_fills_the_grid() {
    let builder = GeneratorBuilder::new()
        .with_rules(free_rules(&[1.0]))
        .with_grid(RegularGrid::new_cartesian_2d(2, 2));
    let (generator, generated) = builder.build_collected().unwrap();
    assert_eq!(generated.len(), 4);
    assert_eq!(generator.cells_left(), 0);
    assert!(generator.to_grid_data().is_some());
}

#[test]
fn invalid_models_are_refused() {
    let mut generator = generator(
        chess_rules(),
        3,
        CellSelectionHeuristic::MinimumRemainingValue,
    );
    for model in [2, 3].map(ModelVariantIndex::new) {
        for cell in [(0, 0), (2, 2)] {
            let result = generator.set_and_propagate(cell, model, Persistence::EveryGeneration);
            assert_eq!(
                result,
                Err(CellSetError::InvalidModelIndex(model)),
                "{cell:?}"
            );
        }
    }
}

#[test]
fn a_finished_generator_only_accepts_the_models_it_has() {
    let mut generator = generator(
        chess_rules(),
        3,
        CellSelectionHeuristic::MinimumRemainingValue,
    );
    let (_, grid) = generator.generate_grid().unwrap();
    let model = variant(&grid[FIRST_CELL]);
    let other = ModelVariantIndex::new(1 - model.get());
    let missing = ModelVariantIndex::new(9);
    let outside = CellIndex::new(100);
    for (cell, request, error) in [
        (
            FIRST_CELL,
            other,
            CellSetError::IllegalModel {
                model: other,
                cell_index: FIRST_CELL,
            },
        ),
        (outside, model, CellSetError::InvalidCellIndex(outside)),
        (
            FIRST_CELL,
            missing,
            CellSetError::InvalidModelIndex(missing),
        ),
    ] {
        let result = generator.set_and_propagate(cell, request, Persistence::EveryGeneration);
        assert_eq!(result, Err(error));
    }
    generator.reinitialize();
    assert_eq!(generator.cells_left(), 9, "no refused request is kept");

    // This one decides every cell of the next generations.
    generator.generate().unwrap();
    let model = variant(&generator.to_grid_data().unwrap()[FIRST_CELL]);
    let result = generator.set_and_propagate(FIRST_CELL, model, Persistence::EveryGeneration);
    assert_eq!(result, Ok(GenerationStatus::Done));
    for _ in 0..10 {
        assert_eq!(generator.reinitialize(), GenerationStatus::Done);
        assert_eq!(
            variant(&generator.to_grid_data().unwrap()[FIRST_CELL]),
            model
        );
    }
}

#[test]
fn a_request_only_lasts_as_long_as_asked() {
    for (persistence, cells_left) in [
        (Persistence::CurrentGeneration, 9),
        (Persistence::EveryGeneration, 0),
    ] {
        let mut generator = generator(
            chess_rules(),
            3,
            CellSelectionHeuristic::MinimumRemainingValue,
        );
        let model = ModelVariantIndex::new(0);
        generator
            .set_and_propagate((1, 1), model, persistence)
            .unwrap();
        generator.reinitialize();
        assert_eq!(generator.cells_left(), cells_left, "{persistence:?}");
    }
}

#[test]
fn a_generation_completed_by_a_request_is_returned_once() {
    let mut generator = generator(
        chess_rules(),
        3,
        CellSelectionHeuristic::MinimumRemainingValue,
    );
    let seed = generator.seed();
    for model in [0, 1, 0, 1].map(ModelVariantIndex::new) {
        generator.reinitialize();
        let request_seed = generator.seed();
        assert_ne!(request_seed, seed);
        let status = generator.set_and_propagate(FIRST_CELL, model, Persistence::CurrentGeneration);
        assert_eq!(status, Ok(GenerationStatus::Done));
        let (info, grid) = generator.generate_grid().unwrap();
        assert_eq!((info.try_count, generator.seed()), (1, request_seed));
        assert_eq!(variant(&grid[FIRST_CELL]), model);
        generator.generate().unwrap();
        assert_ne!(generator.seed(), request_seed);
    }
}

#[test]
fn a_position_outside_the_grid_is_refused() {
    let mut generator = generator(
        chess_rules(),
        3,
        CellSelectionHeuristic::MinimumRemainingValue,
    );
    let model = ModelVariantIndex::new(0);
    let result = generator.set_and_propagate((3, 0), model, Persistence::CurrentGeneration);
    assert_eq!(result, Err(CellSetError::OutsideGrid));
}

#[test]
fn an_initial_grid_gives_its_models_to_the_cells() {
    let builder = || {
        GeneratorBuilder::new()
            .with_rules(free_rules(&[1.0, 1.0, 1.0]))
            .with_grid(RegularGrid::new_cartesian_2d(4, 2))
    };
    let mut initial = RegularGrid::new_cartesian_2d(4, 2).new_grid_data(None);
    assert!(initial.set((3, 0), Some(ModelVariantIndex::new(2))));
    assert!(initial.set((0, 1), Some(ModelVariantIndex::new(1))));
    let (_, generated) = builder()
        .with_initial_grid(initial)
        .unwrap()
        .build_collected()
        .unwrap();
    let generated: Vec<_> = generated
        .iter()
        .map(|cell| (cell.cell_index.get(), cell.model_instance.model_index.get()))
        .collect();
    assert_eq!(generated, [(3, 2), (4, 1)]);

    let first = ModelVariantIndex::new(0);
    let smaller = RegularGrid::new_cartesian_2d(3, 2).new_grid_data(Some(first));
    assert!(matches!(
        builder().with_initial_grid(smaller),
        Err(GeneratorBuilderError::InvalidGridSize {
            initial: 6,
            expected: 8
        })
    ));
    let turned = RegularGrid::new_cartesian_2d(2, 4).new_grid_data(Some(first));
    assert!(matches!(
        builder().with_initial_grid(turned),
        Err(GeneratorBuilderError::InvalidGridShape)
    ));
}

#[test]
fn the_rotations_of_a_model_are_grouped() {
    let mut sockets = SocketCollection::new();
    let side = sockets.create();
    sockets.add_connection(side, [side]);
    let mut models = ModelCollection::new();
    models
        .create(SocketsCartesian2D::Mono(side))
        .with_rotations([CartesianRotation::Rot90, CartesianRotation::Rot270])
        .with_name("road");
    models
        .create(SocketsCartesian2D::Mono(side))
        .with_weight(2.0)
        .with_name("grass");
    let rules = RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap();
    let mut generator = generator(rules, 2, CellSelectionHeuristic::MinimumRemainingValue);
    let texts = |generator: &SquareGenerator| -> Vec<String> {
        let variations = generator.model_variations_on(FIRST_CELL);
        variations.iter().map(ToString::to_string).collect()
    };
    let all = texts(&generator);
    if cfg!(feature = "models-names") {
        assert_eq!(
            all,
            [
                "id: 0, w: 1, road, rotations: 90, 270",
                "id: 1, w: 2, grass, rotation: 0"
            ]
        );
    }
    assert_eq!(all.len(), 2);

    let road = (ModelIndex::new(0), CartesianRotation::Rot270);
    generator
        .set_and_propagate(FIRST_CELL, road, Persistence::CurrentGeneration)
        .unwrap();
    let models: Vec<_> = generator.models_on(FIRST_CELL).collect();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].to_string(), "id: 0, rot: 270");
    assert_eq!(texts(&generator).len(), 1);
    assert!(generator.model_variations_on(CellIndex::new(4)).is_empty());
}

#[test]
fn a_stateful_observer_follows_the_generation() {
    // Each cell differs from its neighbours, which is impossible on a loop of 3 cells.
    let mut builder = GeneratorBuilder::new()
        .with_rules(chess_rules())
        .with_grid(RegularGrid::new_cartesian_2d(3, 1).looping_x())
        .with_rng(RngMode::Seeded(1))
        .with_max_retry_count(0);
    let mut failing = builder.add_queued_stateful_observer();
    let mut generator = builder.build().unwrap();
    assert!(generator.generate().is_err());
    let mut has_seen_a_model = false;
    while let Some(update) = failing.dequeue_one() {
        let known = failing.grid_data().iter().flatten().count();
        match update {
            GenerationUpdate::Generated(_) => has_seen_a_model |= known > 0,
            GenerationUpdate::Reinitializing(_) | GenerationUpdate::Failed(_) => {
                assert_eq!(known, 0);
            }
        }
    }
    assert!(has_seen_a_model);

    let mut builder = GeneratorBuilder::new()
        .with_rules(free_rules(&[1.0, 1.0]))
        .with_grid(RegularGrid::new_cartesian_2d(3, 3))
        .with_rng(RngMode::Seeded(1));
    let mut observer = builder.add_queued_stateful_observer();
    let mut generator = builder.build().unwrap();
    let (_, grid) = generator.generate_grid().unwrap();
    observer.dequeue_all();
    assert!(observer.grid_data().iter().flatten().eq(grid.iter()));

    generator.reinitialize();
    observer.dequeue_all();
    assert!(observer.grid_data().iter().all(Option::is_none));
}

#[test]
fn a_set_cell_is_collected() {
    let mut generator = generator(
        free_rules(&[1.0, 1.0]),
        2,
        CellSelectionHeuristic::MinimumRemainingValue,
    );
    let (status, generated) = generator
        .set_and_propagate_collected(
            (1, 0),
            ModelVariantIndex::new(1),
            Persistence::CurrentGeneration,
        )
        .unwrap();
    assert_eq!(status, GenerationStatus::Ongoing);
    let generated: Vec<_> = generated
        .iter()
        .map(|cell| (cell.cell_index.get(), cell.model_instance.model_index.get()))
        .collect();
    assert_eq!(generated, [(1, 1)]);
}

#[test]
fn initial_cells_that_contradict_each_other_are_refused() {
    let builder = GeneratorBuilder::new()
        .with_rules(chess_rules())
        .with_grid(RegularGrid::new_cartesian_2d(3, 3))
        .with_initial_cells_raw(
            [0, 1].map(|cell| (CellIndex::new(cell), ModelVariantIndex::new(0))),
        );
    assert!(builder.build().is_err());
}

#[test]
fn unusual_weights_are_accepted() {
    for weight in [
        0.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::MAX,
        f32::MIN_POSITIVE,
    ] {
        for heuristic in [
            CellSelectionHeuristic::MinimumRemainingValue,
            CellSelectionHeuristic::MinimumEntropy,
        ] {
            let mut generator = generator(free_rules(&[weight, weight, 1.0]), 3, heuristic);
            generator.generate().unwrap();
            assert_eq!(generator.cells_left(), 0, "weight {weight}, {heuristic:?}");
        }
    }
}

/// The heaviest model is banned at first. The sum of the weights that remain is then rounded to 0.
#[test]
fn entropy_works_with_tiny_weights() {
    let mut sockets = SocketCollection::new();
    let (free, alone) = (sockets.create(), sockets.create());
    sockets.add_connection(free, vec![free]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(alone));
    for _ in 0..2 {
        models
            .create(SocketsCartesian2D::Mono(free))
            .with_weight(1e-30);
    }
    let rules = RulesBuilder::new_cartesian_2d(models, sockets)
        .build()
        .unwrap();
    let mut generator = generator(rules, 3, CellSelectionHeuristic::MinimumEntropy);
    generator.select_and_propagate().unwrap();
    assert_eq!(generator.cells_left(), 8);
    generator.generate().unwrap();
    assert_eq!(generator.cells_left(), 0);
}
