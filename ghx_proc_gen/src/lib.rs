//! 2D and 3D procedural generation with model synthesis, also known as wave function collapse.
//!
//! [`Rules`](generator::rules::Rules) say which models can touch each other. A
//! [`Generator`](generator::Generator) then fills a grid with models that follow these rules.
//!
//! ```
//! use ghx_proc_gen::generator::builder::GeneratorBuilder;
//! use ghx_proc_gen::generator::model::ModelCollection;
//! use ghx_proc_gen::generator::rules::RulesBuilder;
//! use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
//! use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
//!
//! // White touches black, and nothing else.
//! let mut sockets = SocketCollection::new();
//! let (white, black) = (sockets.create(), sockets.create());
//! sockets.add_connection(white, [black]);
//!
//! let mut models = ModelCollection::new();
//! models.create(SocketsCartesian2D::Mono(white));
//! models.create(SocketsCartesian2D::Mono(black));
//!
//! let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;
//! let grid = RegularGrid::new_cartesian_2d(8, 8);
//! let mut generator = GeneratorBuilder::new().with_rules(rules).with_grid(grid).build()?;
//! let (_, chessboard) = generator.generate_grid()?;
//! let cells = chessboard.as_slice();
//! assert_ne!(cells[0].model_index, cells[1].model_index);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod generator;

mod error;

pub use error::{CellSetError, GeneratorBuilderError, GeneratorError, RulesBuilderError};
pub use ghx_grid;

/// Runs the examples of the README as tests.
#[cfg(doctest)]
#[doc = include_str!("../../README.md")]
struct Readme;
