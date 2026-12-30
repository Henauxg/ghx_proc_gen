//! How the generator chooses the next cell.
//!
//! Looking at every cell for each choice would take most of the time on a large grid. The
//! selector keeps the cells sorted instead, and before each choice, it only moves the cells that
//! changed. For `Random`, it keeps a list of the cells that it has not drawn yet.

use std::collections::BTreeMap;
use std::mem;

use ghx_grid::grid::CellIndex;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;

use super::model::ModelVariantIndex;

/// How the generator chooses the next cell, among those that have no model yet.
///
/// With the same rules, each heuristic gives different results, and fails more or less often.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellSelectionHeuristic {
    /// Chooses the cell on which the fewest models still fit. If there are several, chooses a
    /// random one.
    ///
    /// If the models have about the same weight, the results are similar to those of
    /// `MinimumEntropy`.
    #[default]
    MinimumRemainingValue,
    /// Chooses the cell with the lowest Shannon entropy, which depends on the weights of the models
    /// that still fit. If there are several, chooses a random one. Entropies that differ by less
    /// than 0.01 can count as equal.
    ///
    /// If the models have about the same weight, the results are similar to those of
    /// `MinimumRemainingValue`.
    MinimumEntropy,
    /// Chooses a random cell.
    ///
    /// The generation often fails, unless the rules are very simple.
    Random,
}

/// Cells whose entropies differ by less than this can count as equal.
const ENTROPY_STEP: f64 = 1e-2;

/// Chooses the next cell, with the data that the heuristic needs.
#[derive(Debug)]
pub(super) enum CellSelector {
    /// The cells are sorted by the number of models that still fit on them.
    MinimumRemainingValue(SortedCells<usize>),
    /// The cells are sorted by their entropy, as a number of steps of [`ENTROPY_STEP`].
    MinimumEntropy(CellEntropies, SortedCells<i32>),
    /// The cells that were not drawn yet. Some of them can have their model already.
    Random(Vec<CellIndex>),
}

fn all_cells(cells_count: usize) -> impl Iterator<Item = CellIndex> {
    (0..cells_count).map(CellIndex::new)
}

/// The cells that changed since the last choice, each one once.
#[derive(Debug)]
struct ChangedCells {
    cells: Vec<CellIndex>,
    is_changed: Vec<bool>,
}

impl ChangedCells {
    /// Every cell is new, so all of them count as changed.
    fn new(cells_count: usize) -> Self {
        Self {
            cells: all_cells(cells_count).collect(),
            is_changed: vec![true; cells_count],
        }
    }

    fn add(&mut self, cell_index: CellIndex) {
        if let Some(is_changed) = self.is_changed.get_mut(cell_index.get()) {
            if !mem::replace(is_changed, true) {
                self.cells.push(cell_index);
            }
        }
    }

    fn pop(&mut self) -> Option<CellIndex> {
        let cell_index = self.cells.pop()?;
        if let Some(is_changed) = self.is_changed.get_mut(cell_index.get()) {
            *is_changed = false;
        }
        Some(cell_index)
    }
}

/// The cells on which several models still fit, sorted by a value.
#[derive(Debug)]
pub(super) struct SortedCells<V> {
    /// The cells with each value. No list is empty.
    lists: BTreeMap<V, Vec<CellIndex>>,
    /// Where each cell is, or `None` if it is in no list.
    places: Vec<Option<Place<V>>>,
    changed: ChangedCells,
}

#[derive(Clone, Copy, Debug)]
struct Place<V> {
    /// The list of this value contains the cell.
    value: V,
    position: usize,
}

impl<V: Copy + Ord> SortedCells<V> {
    fn new(cells_count: usize) -> Self {
        Self {
            lists: BTreeMap::new(),
            places: vec![None; cells_count],
            changed: ChangedCells::new(cells_count),
        }
    }

    /// Chooses one of the cells with the lowest value, or returns `None` if every cell has a model.
    /// First sorts the cells that changed.
    fn select(
        &mut self,
        possible_models_counts: &[usize],
        value: impl Fn(CellIndex, usize) -> Option<V>,
        rng: &mut StdRng,
    ) -> Option<CellIndex> {
        while let Some(cell_index) = self.changed.pop() {
            self.remove(cell_index);
            let count = possible_models_counts.get(cell_index.get()).copied();
            let count = count.filter(|&count| count > 1);
            if let Some(value) = count.and_then(|count| value(cell_index, count)) {
                self.insert(cell_index, value);
            }
        }
        // Unlike a random `usize`, `choose` gives the same result on 32-bit and 64-bit targets.
        let (_, cells) = self.lists.first_key_value()?;
        cells.choose(rng).copied()
    }

    fn insert(&mut self, cell_index: CellIndex, value: V) {
        if let Some(place) = self.places.get_mut(cell_index.get()) {
            let cells = self.lists.entry(value).or_default();
            let position = cells.len();
            *place = Some(Place { value, position });
            cells.push(cell_index);
        }
    }

    fn remove(&mut self, cell_index: CellIndex) {
        let place = self.places.get_mut(cell_index.get()).and_then(Option::take);
        let Some(Place { value, position }) = place else {
            return;
        };
        let Some(cells) = self.lists.get_mut(&value) else {
            return;
        };
        // This cannot panic, because `places` always contains the position of the cell in its list.
        cells.swap_remove(position);
        if cells.is_empty() {
            self.lists.remove(&value);
        } else if let Some(moved) = cells.get(position) {
            // The last cell of the list is now at the position of the removed one.
            if let Some(place) = self.places.get_mut(moved.get()) {
                *place = Some(Place { value, position });
            }
        }
    }
}

/// The entropy of each cell.
#[derive(Debug)]
pub(super) struct CellEntropies {
    /// The value of every cell at the start of a generation.
    initial: CellEntropy,
    cells: Vec<CellEntropy>,
    models: Vec<ModelWeight>,
}

#[derive(Debug)]
struct ModelWeight {
    weight: f64,
    /// `weight * ln(weight)`
    weight_log_weight: f64,
}

#[derive(Clone, Copy, Debug)]
struct CellEntropy {
    entropy: f64,
    /// The sum of the weights of the models that still fit on the cell. With `f32`, removing a
    /// model that weighs much more than the others would leave a wrong sum.
    weight_sum: f64,
    /// The sum of the `weight * ln(weight)` of the models that still fit on the cell.
    weight_log_weight_sum: f64,
}

impl CellEntropy {
    fn new(weight_sum: f64, weight_log_weight_sum: f64) -> Self {
        Self {
            entropy: weight_sum.ln() - weight_log_weight_sum / weight_sum,
            weight_sum,
            weight_log_weight_sum,
        }
    }
}

impl CellEntropies {
    fn new(weights: &[f32], cells_count: usize) -> Self {
        let models: Vec<ModelWeight> = weights
            .iter()
            .map(|&weight| f64::from(weight))
            .map(|weight| ModelWeight {
                weight,
                weight_log_weight: weight * weight.ln(),
            })
            .collect();
        let weight_sum: f64 = models.iter().map(|model| model.weight).sum();
        let weight_log_weight_sum: f64 = models.iter().map(|model| model.weight_log_weight).sum();
        let initial = CellEntropy::new(weight_sum, weight_log_weight_sum);
        Self {
            initial,
            cells: vec![initial; cells_count],
            models,
        }
    }

    fn remove_model(&mut self, cell_index: CellIndex, model: ModelVariantIndex) {
        let model = self.models.get(model.get());
        if let (Some(cell), Some(model)) = (self.cells.get_mut(cell_index.get()), model) {
            *cell = CellEntropy::new(
                cell.weight_sum - model.weight,
                cell.weight_log_weight_sum - model.weight_log_weight,
            );
        }
    }

    /// Returns the entropy of a cell, as a number of steps of [`ENTROPY_STEP`].
    fn steps(&self, cell_index: CellIndex) -> Option<i32> {
        let cell = self.cells.get(cell_index.get())?;
        // Subtracting the weights of the removed models can round the sum to 0 or less. The entropy
        // is then not a number, which `as` replaces with 0, or minus infinity, which it replaces
        // with `i32::MIN`.
        Some((cell.entropy / ENTROPY_STEP).round() as i32)
    }
}

impl CellSelector {
    pub(super) fn new(
        heuristic: CellSelectionHeuristic,
        weights: &[f32],
        cells_count: usize,
    ) -> Self {
        match heuristic {
            CellSelectionHeuristic::MinimumRemainingValue => {
                Self::MinimumRemainingValue(SortedCells::new(cells_count))
            }
            CellSelectionHeuristic::MinimumEntropy => Self::MinimumEntropy(
                CellEntropies::new(weights, cells_count),
                SortedCells::new(cells_count),
            ),
            CellSelectionHeuristic::Random => Self::Random(all_cells(cells_count).collect()),
        }
    }

    /// Prepares a new generation.
    pub(super) fn reset(&mut self, cells_count: usize) {
        match self {
            Self::MinimumRemainingValue(cells) => *cells = SortedCells::new(cells_count),
            Self::MinimumEntropy(entropies, cells) => {
                entropies.cells.fill(entropies.initial);
                *cells = SortedCells::new(cells_count);
            }
            Self::Random(cells) => {
                cells.clear();
                cells.extend(all_cells(cells_count));
            }
        }
    }

    /// Records that a model does not fit any more on a cell.
    pub(super) fn remove_model(&mut self, cell_index: CellIndex, model: ModelVariantIndex) {
        match self {
            Self::MinimumRemainingValue(cells) => cells.changed.add(cell_index),
            Self::MinimumEntropy(entropies, cells) => {
                entropies.remove_model(cell_index, model);
                cells.changed.add(cell_index);
            }
            Self::Random(_) => {}
        }
    }

    /// Records that a cell got its model.
    pub(super) fn close_cell(&mut self, cell_index: CellIndex) {
        match self {
            Self::MinimumRemainingValue(cells) => cells.changed.add(cell_index),
            Self::MinimumEntropy(_, cells) => cells.changed.add(cell_index),
            Self::Random(_) => {}
        }
    }

    /// Chooses a cell on which several models still fit, or returns `None` if there is none.
    pub(super) fn select(
        &mut self,
        possible_models_counts: &[usize],
        rng: &mut StdRng,
    ) -> Option<CellIndex> {
        match self {
            Self::MinimumRemainingValue(cells) => {
                cells.select(possible_models_counts, |_, count| Some(count), rng)
            }
            Self::MinimumEntropy(entropies, cells) => {
                let value = |cell_index, _| entropies.steps(cell_index);
                cells.select(possible_models_counts, value, rng)
            }
            Self::Random(cells) => loop {
                // This moves a random cell to the end. It gives the same cell on 32-bit and 64-bit
                // targets, unlike `gen_range` with a `usize`.
                cells.partial_shuffle(rng, 1);
                let cell_index = cells.pop()?;
                let is_open = |&count: &usize| count > 1;
                if possible_models_counts
                    .get(cell_index.get())
                    .is_some_and(is_open)
                {
                    return Some(cell_index);
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::{Rng, SeedableRng};

    use super::CellSelectionHeuristic::{MinimumEntropy, MinimumRemainingValue, Random};
    use super::*;

    const CELLS_COUNT: usize = 60;
    /// One model weighs much more than the others. The entropy of a cell increases without it.
    const WEIGHTS: [f32; 6] = [1.0, 2.0, 0.5, 20.0, 1.0, 0.1];

    /// The cells of a generation without rules, where a test removes any model from any cell.
    struct Cells {
        counts: Vec<usize>,
        models: Vec<Vec<usize>>,
        selector: CellSelector,
    }

    impl Cells {
        fn new(heuristic: CellSelectionHeuristic) -> Self {
            let selector = CellSelector::new(heuristic, &WEIGHTS, CELLS_COUNT);
            Self {
                counts: vec![WEIGHTS.len(); CELLS_COUNT],
                models: vec![(0..WEIGHTS.len()).collect(); CELLS_COUNT],
                selector,
            }
        }

        fn remove_random_model(&mut self, rng: &mut StdRng) {
            let cell = rng.gen_range(0..CELLS_COUNT);
            if self.counts[cell] > 1 {
                let model = rng.gen_range(0..self.models[cell].len());
                self.remove_model(cell, self.models[cell][model]);
            }
        }

        fn remove_model(&mut self, cell: usize, model: usize) {
            self.counts[cell] -= 1;
            self.models[cell].retain(|&other| other != model);
            let model = ModelVariantIndex::new(model);
            self.selector.remove_model(CellIndex::new(cell), model);
        }

        fn close(&mut self, cell: CellIndex) {
            self.counts[cell.get()] = 1;
            self.selector.close_cell(cell);
        }

        /// Returns the entropy of an open cell, from the weights of the models that are left.
        fn entropy(&self, cell: usize) -> f64 {
            let weights = self.models[cell]
                .iter()
                .map(|&model| f64::from(WEIGHTS[model]));
            let sum: f64 = weights.clone().sum();
            -weights.map(|w| w / sum * (w / sum).ln()).sum::<f64>()
        }

        fn open_cells(&self) -> impl Iterator<Item = usize> + '_ {
            (0..CELLS_COUNT).filter(|&cell| self.counts[cell] > 1)
        }
    }

    /// Chooses cells until none is left, and checks each choice with `is_best`.
    fn check_choices(heuristic: CellSelectionHeuristic, is_best: impl Fn(&Cells, usize) -> bool) {
        let mut rng = StdRng::seed_from_u64(1);
        let mut cells = Cells::new(heuristic);
        for is_interrupted in [true, false] {
            let mut choices = 0;
            loop {
                if is_interrupted && choices == 5 {
                    break;
                }
                for _ in 0..rng.gen_range(0..4) {
                    cells.remove_random_model(&mut rng);
                }
                let Some(cell) = cells.selector.select(&cells.counts, &mut rng) else {
                    break;
                };
                assert!(cells.counts[cell.get()] > 1, "{cell} has a model");
                assert!(is_best(&cells, cell.get()), "{cell}, {heuristic:?}");
                cells.close(cell);
                choices += 1;
            }
            if !is_interrupted {
                assert_eq!(cells.open_cells().count(), 0, "{heuristic:?}");
                assert!(choices > CELLS_COUNT / 4, "only {choices} choices");
            }

            // The second generation starts from the same state.
            cells.counts.fill(WEIGHTS.len());
            cells.models.fill((0..WEIGHTS.len()).collect());
            cells.selector.reset(CELLS_COUNT);
        }
    }

    #[test]
    fn the_chosen_cell_has_the_fewest_models() {
        check_choices(MinimumRemainingValue, |cells, chosen| {
            let counts = cells.open_cells().map(|cell| cells.counts[cell]);
            counts.min() == Some(cells.counts[chosen])
        });
    }

    #[test]
    fn the_chosen_cell_has_the_lowest_entropy() {
        check_choices(MinimumEntropy, |cells, chosen| {
            // Rounding makes entropies equal that are close to each other.
            let limit = cells.entropy(chosen) - 1.1 * ENTROPY_STEP;
            cells.open_cells().all(|cell| cells.entropy(cell) > limit)
        });
    }

    #[test]
    fn random_chooses_every_open_cell() {
        check_choices(Random, |_, _| true);
    }

    /// A cell that has had its value for longer than another one has the same chance.
    #[test]
    fn cells_with_the_same_value_are_chosen_equally_often() {
        const TRIES: u64 = 2000;

        for heuristic in [MinimumRemainingValue, MinimumEntropy] {
            let mut chosen_counts: BTreeMap<usize, u64> = BTreeMap::new();
            for seed in 0..TRIES {
                let mut rng = StdRng::seed_from_u64(seed);
                let mut cells = Cells::new(heuristic);
                for cell in 0..20 {
                    cells.remove_model(cell, 1);
                }
                for _ in 0..10 {
                    let chosen = cells.selector.select(&cells.counts, &mut rng).unwrap();
                    assert!(chosen.get() < 20);
                    cells.close(chosen);
                }
                for cell in 20..30 {
                    cells.remove_model(cell, 1);
                }
                let chosen = cells.selector.select(&cells.counts, &mut rng).unwrap();
                *chosen_counts.entry(chosen.get()).or_default() += 1;
            }
            // 10 old cells and 10 new ones are left each time.
            let new_count: u64 = chosen_counts.range(20..30).map(|(_, count)| count).sum();
            let share = new_count as f64 / TRIES as f64;
            assert!((0.45..0.55).contains(&share), "{share}, {heuristic:?}");
            assert_eq!(chosen_counts.len(), 30, "{heuristic:?}");
        }
    }

    #[test]
    fn the_entropy_is_right_without_the_heaviest_model() {
        let cell = CellIndex::new(0);
        let mut entropies = CellEntropies::new(&[1e8, 1.0, 3.0, 3.0], 1);
        entropies.remove_model(cell, ModelVariantIndex::new(0));
        let expected = CellEntropies::new(&[1.0, 3.0, 3.0], 1);
        assert_eq!(entropies.steps(cell), expected.steps(cell));
    }
}
