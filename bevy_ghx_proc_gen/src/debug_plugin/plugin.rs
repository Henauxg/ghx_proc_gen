use std::marker::PhantomData;

use bevy::app::{App, Plugin, PluginGroup, PluginGroupBuilder, Update};
use bevy::color::Color;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::Res;
use bevy::input::keyboard::KeyCode;
use bevy::input::ButtonInput;
use bevy_ghx_grid::debug_plugin::{
    toggle_debug_grids_visibilities, toggle_grid_markers_visibilities,
};
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;

use crate::assets::BundleInserter;
use crate::spawner_plugin::ProcGenSpawnerPlugin;

use super::cursor;
#[cfg(feature = "tools-panel")]
use super::editor;
use super::generation::{self, GenerationViewMode};
#[cfg(feature = "picking")]
use super::picking;
#[cfg(feature = "tools-panel")]
use super::tools_panel;

/// Where to show the information about the cells under the cursors.
#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum CursorUiMode {
    /// Nowhere. The panel "Generation tools" still describes the selected cell.
    #[default]
    None,
    /// In a text at the bottom left of the screen.
    Panel,
    /// Next to each cursor.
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugPluginConfig {
    /// When to generate the cells.
    pub generation_view_mode: GenerationViewMode,
    /// Where to show the information about the cells under the cursors.
    pub cursor_ui_mode: CursorUiMode,
    /// Whether to add the panel "Generation tools". It is on by default, but the panel only exists
    /// with the feature `tools-panel`. Add the plugins of Bevy that show a user interface, such as
    /// `DefaultPlugins`, before this one.
    pub has_tools_panel: bool,
}

impl Default for DebugPluginConfig {
    fn default() -> Self {
        Self {
            generation_view_mode: GenerationViewMode::default(),
            cursor_ui_mode: CursorUiMode::default(),
            has_tools_panel: true,
        }
    }
}

/// Runs the [`Generator`](ghx_proc_gen::generator::Generator) components, step by step or at once,
/// and shows cursors on their grids.
///
/// The entity of a generator also needs its [`RegularGrid`], a [`QueuedObserver`] of the generator,
/// and a [`DebugGridView3d`] or a [`DebugGridView2d`]. With the feature `tools-panel`, it also
/// shows the panel "Generation tools" at the right of the window. The panel adds the
/// `FeathersCorePlugin` of Bevy. If your app adds the `FeathersPlugins` itself, add them first.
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
        #[cfg(feature = "tools-panel")]
        {
            editor::add_systems::<C>(app);
            tools_panel::add_systems::<C>(app);
        }
    }
}

/// What does not depend on the coordinate system. It is added once.
struct SharedPlugin(DebugPluginConfig);

impl Plugin for SharedPlugin {
    fn build(&self, app: &mut App) {
        use bevy::ecs::schedule::IntoScheduleConfigs;

        let config = self.0;
        app.init_resource::<ProcGenKeyBindings>().add_systems(
            Update,
            (
                toggle_debug_grids_visibilities.run_if(is_just_pressed(|keys| keys.toggle_grids)),
                toggle_grid_markers_visibilities
                    .run_if(is_just_pressed(|keys| keys.toggle_markers)),
            ),
        );
        generation::add_shared_systems(app, config.generation_view_mode);
        cursor::add_shared_systems(app, config.cursor_ui_mode);
        #[cfg(feature = "picking")]
        picking::add_shared_systems(app, config.cursor_ui_mode);
        #[cfg(feature = "tools-panel")]
        {
            editor::add_shared_systems(app);
            tools_panel::add_shared_systems(app, config.has_tools_panel);
        }
    }
}

/// Returns a condition for the systems that react to a key of the [`ProcGenKeyBindings`].
pub(super) fn is_just_pressed(
    key: fn(&ProcGenKeyBindings) -> KeyCode,
) -> impl Fn(Res<ButtonInput<KeyCode>>, Res<ProcGenKeyBindings>) -> bool + Clone {
    move |keys, key_bindings| keys.just_pressed(key(&key_bindings))
}

#[cfg(feature = "tools-panel")]
pub(super) use super::tools_panel::is_menu_open as shortcuts_are_paused;

/// Nothing else uses the keys of the plugin without the panel.
#[cfg(not(feature = "tools-panel"))]
pub(super) fn shortcuts_are_paused() -> bool {
    false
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
///
/// The panel "Generation tools" lists the keys that it finds at startup, so insert this resource
/// before.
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
    /// Generates one step while the generation is paused, or with
    /// [`GenerationViewMode::StepByStepManual`].
    pub step: KeyCode,
    /// Generates while it is pressed, with [`GenerationViewMode::StepByStepManual`].
    pub continuous_step: KeyCode,

    /// Shows or hides the panel "Generation tools", with the feature `tools-panel`.
    pub toggle_panel: KeyCode,
    /// Shows or hides the grids.
    pub toggle_grids: KeyCode,
    /// Shows or hides the markers.
    pub toggle_markers: KeyCode,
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
            toggle_panel: KeyCode::F1,
            toggle_grids: KeyCode::F2,
            toggle_markers: KeyCode::F3,
        }
    }
}
