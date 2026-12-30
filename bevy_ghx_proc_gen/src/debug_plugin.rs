//! Plugins that show a generation step by step, with cursors that inspect the cells, and a panel
//! that controls the generation and paints models.

pub mod cursor;
#[cfg(feature = "tools-panel")]
pub mod editor;
pub mod generation;
#[cfg(feature = "picking")]
pub mod picking;
#[cfg(feature = "tools-panel")]
pub mod tools_panel;

mod plugin;

pub use plugin::{
    CursorUiMode, DebugPluginConfig, GridCursorsUiSettings, ProcGenDebugPlugins,
    ProcGenDebugRunnerPlugin, ProcGenKeyBindings,
};
