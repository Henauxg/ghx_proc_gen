use std::marker::PhantomData;

use bevy::app::{App, Plugin, PluginGroup, PluginGroupBuilder};
use bevy::color::Color;
use bevy::ecs::resource::Resource;
use bevy::input::keyboard::KeyCode;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;

use crate::assets::BundleInserter;
use crate::spawner_plugin::ProcGenSpawnerPlugin;

use super::cursor;
#[cfg(feature = "egui-edit")]
use super::egui_editor;
use super::generation::{self, GenerationViewMode};
#[cfg(feature = "picking")]
use super::picking;

/// Where to show the information about the cells under the cursors.
#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum CursorUiMode {
    /// Nowhere.
    None,
    /// In a panel in a corner of the screen.
    Panel,
    /// Next to each cursor.
    #[default]
    Overlay,
}

/// The style of the information about the cells under the cursors.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct GridCursorsUiSettings {
    /// The size of the text.
    pub font_size: f32,
    /// The color behind the text.
    pub background_color: Color,
    /// The color of the text.
    pub text_color: Color,
}

impl Default for GridCursorsUiSettings {
    fn default() -> Self {
        Self {
            font_size: 16.0,
            background_color: Color::srgba(0.0, 0.0, 0.0, 0.45),
            text_color: Color::WHITE,
        }
    }
}

/// The settings of a [`ProcGenDebugRunnerPlugin`].
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugPluginConfig {
    /// When to generate the cells.
    pub generation_view_mode: GenerationViewMode,
    /// Where to show the information about the cells under the cursors.
    pub cursor_ui_mode: CursorUiMode,
}

/// Runs the [`Generator`](ghx_proc_gen::generator::Generator) components, step by step or at once,
/// and shows cursors on their grids.
///
/// The entity of a generator also needs its [`RegularGrid`], a [`QueuedObserver`] of the generator,
/// and a [`DebugGridView3d`] or a [`DebugGridView2d`]. With the feature `egui-edit`, the editor
/// needs the `EguiPlugin` of `bevy_egui`.
///
/// Add one plugin for each coordinate system that you use. They share the settings of the first
/// one. The app also needs the plugin [`GridDebugPlugin`] for each of these coordinate systems.
/// Without it, the grids, the cursors and the markers of failed cells are not visible.
///
/// To change the keys or the start of the generation, insert the resources [`ProcGenKeyBindings`]
/// and [`GenerationControl`](super::generation::GenerationControl).
///
/// [`RegularGrid`]: ghx_proc_gen::ghx_grid::regular_grid::RegularGrid
/// [`QueuedObserver`]: ghx_proc_gen::generator::observer::QueuedObserver
/// [`DebugGridView3d`]: bevy_ghx_grid::debug_plugin::view::DebugGridView3d
/// [`DebugGridView2d`]: bevy_ghx_grid::debug_plugin::view::DebugGridView2d
/// [`GridDebugPlugin`]: bevy_ghx_grid::debug_plugin::GridDebugPlugin
#[derive(Default, Clone, Copy, Debug)]
pub struct ProcGenDebugRunnerPlugin<C: CoordinateSystem> {
    /// The settings.
    pub config: DebugPluginConfig,
    #[doc(hidden)]
    pub typestate: PhantomData<C>,
}

impl<C: CoordinateSystem> Plugin for ProcGenDebugRunnerPlugin<C> {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SharedPlugin>() {
            app.add_plugins(SharedPlugin(self.config));
        }
        generation::add_systems::<C>(app);
        cursor::add_systems::<C>(app);
        #[cfg(feature = "picking")]
        picking::add_systems::<C>(app);
        #[cfg(feature = "egui-edit")]
        egui_editor::add_systems::<C>(app);
    }
}

/// What does not depend on the coordinate system. It is added once.
struct SharedPlugin(DebugPluginConfig);

impl Plugin for SharedPlugin {
    fn build(&self, app: &mut App) {
        let DebugPluginConfig {
            generation_view_mode,
            cursor_ui_mode,
        } = self.0;
        app.init_resource::<ProcGenKeyBindings>();
        generation::add_shared_systems(app, generation_view_mode);
        cursor::add_shared_systems(app, cursor_ui_mode);
        #[cfg(feature = "picking")]
        picking::add_shared_systems(app, cursor_ui_mode);
        #[cfg(feature = "egui-edit")]
        egui_editor::add_shared_systems(app);
    }
}

/// Runs the generators and spawns their cells: a [`ProcGenDebugRunnerPlugin`] and a
/// [`ProcGenSpawnerPlugin`].
#[derive(Default, Clone, Copy, Debug)]
pub struct ProcGenDebugPlugins<C: CoordinateSystem, A: BundleInserter> {
    /// The settings.
    pub config: DebugPluginConfig,
    #[doc(hidden)]
    pub typestate: PhantomData<(C, A)>,
}

impl<C: CoordinateSystem, A: BundleInserter> PluginGroup for ProcGenDebugPlugins<C, A> {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ProcGenDebugRunnerPlugin::<C> {
                config: self.config,
                typestate: PhantomData,
            })
            .add(ProcGenSpawnerPlugin::<C, A>::new())
    }
}

/// The keys of the [`ProcGenDebugRunnerPlugin`]. Each one is the position of a key on a QWERTY
/// keyboard.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct ProcGenKeyBindings {
    /// Moves the selection to the previous cell on the current axis.
    pub prev_cell: KeyCode,
    /// Moves the selection to the next cell on the current axis.
    pub next_cell: KeyCode,
    /// Chooses the X axis of the grid while it is pressed.
    pub cursor_x_axis: KeyCode,
    /// Chooses the Y axis of the grid while it is pressed.
    pub cursor_y_axis: KeyCode,
    /// Chooses the Z axis of the grid while it is pressed.
    pub cursor_z_axis: KeyCode,
    /// Removes the selection.
    pub deselect: KeyCode,
    /// Moves the selection to another grid.
    pub switch_grid: KeyCode,

    /// Pauses the generation, or continues it.
    pub pause_toggle: KeyCode,
    /// Generates one step, with [`GenerationViewMode::StepByStepManual`].
    pub step: KeyCode,
    /// Generates while it is pressed, with [`GenerationViewMode::StepByStepManual`].
    pub continuous_step: KeyCode,
}

impl Default for ProcGenKeyBindings {
    fn default() -> Self {
        Self {
            prev_cell: KeyCode::ArrowLeft,
            next_cell: KeyCode::ArrowRight,
            cursor_x_axis: KeyCode::KeyX,
            cursor_y_axis: KeyCode::KeyY,
            cursor_z_axis: KeyCode::KeyZ,
            deselect: KeyCode::Escape,
            switch_grid: KeyCode::Tab,
            pause_toggle: KeyCode::Space,
            step: KeyCode::ArrowDown,
            continuous_step: KeyCode::ArrowUp,
        }
    }
}
