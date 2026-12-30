//! How the generator chooses the next cell.

use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::grid::CellIndex;
use rand::rngs::StdRng;
use rand::Rng;

use super::model::ModelVariantIndex;
use super::rules::Rules;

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
    /// that still fit. If there are several, chooses a random one.
    ///
    /// If the models have about the same weight, the results are similar to those of
    /// `MinimumRemainingValue`.
    MinimumEntropy,
    /// Chooses a random cell.
    ///
    /// The generation often fails, unless the rules are very simple.
    Random,
}

/// The upper limit of the random number that decides between cells with the same value.
const MAX_NOISE: f32 = 1e-2;

/// Chooses the next cell, with the data that the heuristic needs.
#[derive(Debug)]
pub(super) enum CellSelector {
    MinimumRemainingValue,
    MinimumEntropy(CellEntropies),
    Random,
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
    weight: f32,
    /// `weight * ln(weight)`
    weight_log_weight: f32,
}

#[derive(Clone, Copy, Debug)]
struct CellEntropy {
    entropy: f32,
    /// The sum of the weights of the models that still fit on the cell.
    weight_sum: f32,
    /// The sum of the `weight * ln(weight)` of the models that still fit on the cell.
    weight_log_weight_sum: f32,
}

impl CellEntropy {
    fn new(weight_sum: f32, weight_log_weight_sum: f32) -> Self {
        let entropy = weight_sum.ln() - weight_log_weight_sum / weight_sum;
        // Subtracting the weights of the removed models can round the sum to 0 or less. The entropy
        // is then not a number, and no comparison would select the cell.
        let entropy = if entropy.is_nan() { 0.0 } else { entropy };
        Self {
            entropy,
            weight_sum,
            weight_log_weight_sum,
        }
    }
}

impl CellEntropies {
    fn new<C: CoordinateSystem>(rules: &Rules<C>, cells_count: usize) -> Self {
        let models: Vec<ModelWeight> = rules
            .weights()
            .iter()
            .map(|&weight| ModelWeight {
                weight,
                weight_log_weight: weight * weight.ln(),
            })
            .collect();
        let weight_sum: f32 = models.iter().map(|model| model.weight).sum();
        let weight_log_weight_sum: f32 = models.iter().map(|model| model.weight_log_weight).sum();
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
}

impl CellSelector {
    pub(super) fn new<C: CoordinateSystem>(
        heuristic: CellSelectionHeuristic,
        rules: &Rules<C>,
        cells_count: usize,
    ) -> Self {
        match heuristic {
            CellSelectionHeuristic::MinimumRemainingValue => Self::MinimumRemainingValue,
            CellSelectionHeuristic::MinimumEntropy => {
                Self::MinimumEntropy(CellEntropies::new(rules, cells_count))
            }
            CellSelectionHeuristic::Random => Self::Random,
        }
    }

    /// Prepares a new generation.
    pub(super) fn reset(&mut self) {
        if let Self::MinimumEntropy(entropies) = self {
            entropies.cells.fill(entropies.initial);
        }
    }

    /// Records that a model does not fit any more on a cell.
    pub(super) fn remove_model(&mut self, cell_index: CellIndex, model: ModelVariantIndex) {
        if let Self::MinimumEntropy(entropies) = self {
            entropies.remove_model(cell_index, model);
        }
    }

    /// Chooses a cell on which several models still fit, or returns `None` if there is none.
    pub(super) fn select(
        &self,
        possible_models_counts: &[usize],
        rng: &mut StdRng,
    ) -> Option<CellIndex> {
        match self {
            Self::MinimumRemainingValue => {
                select_minimum_remaining_value(possible_models_counts, rng)
            }
            Self::MinimumEntropy(entropies) => {
                select_minimum_entropy(possible_models_counts, &entropies.cells, rng)
            }
            Self::Random => {
                let candidates: Vec<CellIndex> = possible_models_counts
                    .iter()
                    .enumerate()
                    .filter_map(|(cell_index, &count)| {
                        (count > 1).then_some(CellIndex::new(cell_index))
                    })
                    .collect();
                if candidates.is_empty() {
                    return None;
                }
                candidates.get(rng.gen_range(0..candidates.len())).copied()
            }
        }
    }
}

fn select_minimum_remaining_value(
    possible_models_counts: &[usize],
    rng: &mut StdRng,
) -> Option<CellIndex> {
    let mut min = f32::MAX;
    let mut selected = None;
    for (cell_index, &count) in possible_models_counts.iter().enumerate() {
        if count > 1 {
            let value = count as f32 + MAX_NOISE * rng.gen::<f32>();
            if value < min {
                min = value;
                selected = Some(CellIndex::new(cell_index));
            }
        }
    }
    selected
}

fn select_minimum_entropy(
    possible_models_counts: &[usize],
    cells: &[CellEntropy],
    rng: &mut StdRng,
) -> Option<CellIndex> {
    let mut min = f32::MAX;
    let mut selected = None;
    let counted_cells = possible_models_counts.iter().zip(cells);
    for (cell_index, (&count, cell)) in counted_cells.enumerate() {
        if count > 1 && cell.entropy < min {
            let value = cell.entropy + MAX_NOISE * rng.gen::<f32>();
            if value < min {
                min = value;
                selected = Some(CellIndex::new(cell_index));
            }
        }
    }
    selected
}
