use bevy::app::{App, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::SystemSet;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::theme::UiTheme;
use bevy::feathers::FeathersCorePlugin;
use bevy::input_focus::InputFocus;
use bevy::picking::cursor::DefaultCursor;
use bevy::picking::hover::Hovered;
use bevy::ui::{Display, Node};
use bevy::ui_widgets::MenuPopup;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;

use crate::debug_plugin::cursor::update_cursors_info_on_cursors_changes;
use crate::debug_plugin::generation::GenerationViewMode;
use crate::debug_plugin::plugin::{is_just_pressed, ProcGenKeyBindings};

use super::{content, layout, models, widgets};

/// Whether the panel is shown.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolsPanelConfig {
    /// Whether the panel is shown and the brush can paint.
    pub enabled: bool,
}

impl Default for ToolsPanelConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Marks the root of the panel.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ToolsPanelRoot;

/// Reads the generators, then updates the panel.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PanelSystems {
    Read,
    Show,
}

/// Adds what the panel needs once, for the grids of every coordinate system.
pub(in crate::debug_plugin) fn add_shared_systems(app: &mut App, is_shown: bool) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.init_resource::<ToolsPanelConfig>();
    if !is_shown {
        return;
    }
    if !app.world().contains_resource::<UiTheme>() {
        app.insert_resource(UiTheme(create_dark_theme()));
    }
    if !app.is_plugin_added::<FeathersCorePlugin>() {
        // The plugin replaces the mouse cursor of the app.
        let cursor = app.world_mut().remove_resource::<DefaultCursor>();
        app.add_plugins(FeathersCorePlugin);
        if let Some(cursor) = cursor {
            app.insert_resource(cursor);
        }
    }
    widgets::add_systems(app);
    layout::embed_icons(app);

    app.init_resource::<content::GenerationSummary>()
        .configure_sets(Update, (PanelSystems::Read, PanelSystems::Show).chain())
        .add_systems(Startup, spawn_panel)
        .add_systems(
            Update,
            (
                toggle_tools_panel
                    .run_if(is_just_pressed(|keys| keys.toggle_panel))
                    .before(PanelSystems::Show),
                content::forget_summary.before(PanelSystems::Read),
                (
                    show_or_hide_panel,
                    release_focus,
                    content::update_texts,
                    content::update_state,
                    content::update_buttons,
                    content::update_switches,
                    content::update_view_mode,
                    models::update_rows,
                    models::update_selected_row,
                    models::update_rotations,
                    models::update_selected_rotation,
                    models::limit_list_height,
                )
                    .chain()
                    .in_set(PanelSystems::Show),
            ),
        );
}

/// Adds the systems that read the generators of one coordinate system, if there is a panel.
pub(in crate::debug_plugin) fn add_systems<C: CoordinateSystem>(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    if app
        .world()
        .contains_resource::<content::GenerationSummary>()
    {
        app.add_systems(
            Update,
            content::read_generation::<C>
                .in_set(PanelSystems::Read)
                .after(update_cursors_info_on_cursors_changes::<C>),
        );
    }
}

fn spawn_panel(
    mut commands: Commands,
    key_bindings: Res<ProcGenKeyBindings>,
    view_mode: Res<GenerationViewMode>,
) {
    use bevy::scene::CommandsSceneExt;

    commands.queue_spawn_scene(layout::panel(&key_bindings, *view_mode));
}

/// Returns whether the panel is shown, as a condition for systems.
#[must_use]
pub fn tools_panel_enabled(config: Res<ToolsPanelConfig>) -> bool {
    config.enabled
}

/// Shows or hides the panel.
pub fn toggle_tools_panel(mut config: ResMut<ToolsPanelConfig>) {
    config.enabled = !config.enabled;
}

/// Returns whether the mouse is over the panel, as a condition for systems. A camera that reacts to
/// the mouse can use it to ignore what the user does in the panel.
#[must_use]
pub fn is_pointer_over_tools_panel(panels: Query<&Hovered, With<ToolsPanelRoot>>) -> bool {
    panels.iter().any(Hovered::get)
}

/// Returns whether a menu of the panel is open. It then uses the keyboard.
pub(in crate::debug_plugin) fn is_menu_open(
    focus: Option<Res<InputFocus>>,
    parents: Query<&ChildOf>,
    panels: Query<(), With<ToolsPanelRoot>>,
) -> bool {
    let Some(focused) = focus.and_then(|focus| focus.get()) else {
        return false;
    };
    // `release_focus` leaves the focus only to a menu.
    parents
        .iter_ancestors(focused)
        .any(|entity| panels.contains(entity))
}

/// Takes the focus from the widgets of the panel, except from an open menu. Otherwise, a button
/// would react to the Space key after a click, in addition to the shortcut of the plugin. A hidden
/// panel also loses its menu, which closes without the focus.
fn release_focus(
    config: Res<ToolsPanelConfig>,
    mut focus: ResMut<InputFocus>,
    parents: Query<&ChildOf>,
    panels: Query<(), With<ToolsPanelRoot>>,
    menus: Query<(), With<MenuPopup>>,
) {
    let Some(focused) = focus.get() else {
        return;
    };
    let is_in_panel = parents
        .iter_ancestors(focused)
        .any(|entity| panels.contains(entity));
    let is_in_menu = menus.contains(focused)
        || parents
            .iter_ancestors(focused)
            .any(|entity| menus.contains(entity));
    if is_in_panel && !(is_in_menu && config.enabled) {
        focus.clear();
    }
}

fn show_or_hide_panel(
    config: Res<ToolsPanelConfig>,
    mut panels: Query<&mut Node, With<ToolsPanelRoot>>,
) {
    let display = if config.enabled {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panels {
        if node.display != display {
            node.display = display;
        }
    }
}
