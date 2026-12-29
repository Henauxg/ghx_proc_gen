//! Plugins that show a generation step by step, with cursors that inspect the cells and an editor
//! that sets their models.

pub mod cursor;
#[cfg(feature = "egui-edit")]
pub mod egui_editor;
pub mod generation;
#[cfg(feature = "picking")]
pub mod picking;

mod plugin;

pub use plugin::{
    CursorUiMode, DebugPluginConfig, GridCursorsUiSettings, ProcGenDebugPlugins,
    ProcGenDebugRunnerPlugin, ProcGenKeyBindings,
};
