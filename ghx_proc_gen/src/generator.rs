//! The generator, and what it needs: models, sockets, rules and a grid.

pub mod builder;
pub mod cell_heuristic;
pub mod model;
pub mod observer;
pub mod rules;
pub mod socket;

#[expect(
    clippy::module_inception,
    reason = "the file is named after its main type"
)]
mod generator;
mod rotation;
mod solver;

pub use generator::{
    GeneratedCell, GenerationInfo, GenerationStatus, Generator, ModelSelectionHeuristic,
    ModelVariations, Persistence, RngMode,
};
