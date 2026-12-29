//! The errors of this crate.

use ghx_grid::grid::GridIndex;
use ghx_grid::rotation::GridRotation;
use thiserror::Error;

use crate::generator::model::{ModelIndex, ModelVariantIndex};

/// The error of a generation that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("no model fits on the cell {cell_index}")]
#[non_exhaustive]
pub struct GeneratorError {
    /// The cell on which no model fits.
    pub cell_index: GridIndex,
}

/// The error of a [`RulesBuilder`](crate::generator::rules::RulesBuilder).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum RulesBuilderError {
    /// There are no sockets, or no model has an allowed rotation.
    #[error("the rules need at least one model and one socket")]
    NoModelsOrSockets,
    /// A connection uses a rotation that does not exist in the coordinate system of the rules, such
    /// as a rotation by 60° on a square grid.
    #[error("the coordinate system of the rules does not have the rotation {0:?} of a connection")]
    InvalidRotation(GridRotation),
}

/// The error of an operation that sets the model of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CellSetError {
    /// The rules have no model variant with this index.
    #[error("the rules have no model variant with the index {0}")]
    InvalidModelIndex(ModelVariantIndex),
    /// The rules do not have this rotation of this model.
    #[error("the rules do not have the model {model_index} with the rotation {rotation:?}")]
    InvalidModelRef {
        /// The index of the model.
        model_index: ModelIndex,
        /// The rotation of the model.
        rotation: GridRotation,
    },
    /// The grid has no cell with this index.
    #[error("the grid has no cell with the index {0}")]
    InvalidCellIndex(GridIndex),
    /// A position is outside the grid.
    #[error("the position of the cell is outside the grid")]
    OutsideGrid,
    /// The model does not fit on the cell.
    #[error("the model variant {model} does not fit on the cell {cell_index}")]
    IllegalModel {
        /// The index of the model variant.
        model: ModelVariantIndex,
        /// The index of the cell.
        cell_index: GridIndex,
    },
    /// The model fits on the cell, but then no model fits on another one.
    #[error(transparent)]
    GenerationError(#[from] GeneratorError),
}

/// The error of a [`GeneratorBuilder`](crate::generator::builder::GeneratorBuilder).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GeneratorBuilderError {
    /// An initial cell cannot be set.
    #[error("cannot set the initial cells: {0}")]
    InitialCellSetError(#[from] CellSetError),
    /// The grid of the initial cells does not have as many cells as the grid of the generator.
    #[error("the initial grid has {initial} cells, but the grid has {expected}")]
    InvalidGridSize {
        /// The number of cells of the initial grid.
        initial: usize,
        /// The number of cells of the grid of the generator.
        expected: usize,
    },
    /// The grid of the initial cells has as many cells as the grid of the generator, but not the
    /// same number on each axis.
    #[error("the initial grid does not have the same size on each axis as the grid")]
    InvalidGridShape,
}
