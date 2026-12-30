//! What the panel is made of.

use bevy::app::App;
use bevy::asset::embedded_asset;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::observer::On;
use bevy::ecs::system::ResMut;
use bevy::feathers::constants::{fonts, icons, size};
use bevy::feathers::containers::pane_header;
use bevy::feathers::controls::{
    list_rows_from_strings, ButtonVariant, FeathersButton, FeathersScrollbar, FeathersSelect,
    FeathersToggleSwitch, FeathersToolButton,
};
use bevy::feathers::display::{caption, icon, label, label_dim, label_small};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::{InheritableThemeTextColor, ThemeBackgroundColor, ThemedText};
use bevy::feathers::tokens;
use bevy::input::keyboard::KeyCode;
use bevy::picking::hover::Hovered;
use bevy::prelude::{bsn, bsn_list, Scene, SceneList};
use bevy::scene::on;
use bevy::text::{FontSourceTemplate, TextFont};
use bevy::ui::widget::Text;
use bevy::ui::{
    percent, px, AlignItems, BackgroundColor, BorderRadius, FlexDirection, JustifyContent, Node,
    Overflow, PositionType, UiRect, Val,
};
use bevy::ui_widgets::{Activate, ControlOrientation, ListBox, ScrollArea};

use crate::debug_plugin::editor::BrushEvent;
use crate::debug_plugin::generation::{GenerationControl, GenerationRequest, GenerationViewMode};
use crate::debug_plugin::plugin::ProcGenKeyBindings;

use super::content::{
    self, BrushRow, PanelButton, PanelText, ProgressBar, RunIcon, SettingSwitch, StateDot,
    ViewModeRow, ViewModeSelect,
};
use super::models::{self, ModelsBox, ModelsList, PanelBody, RotationsRow};
use super::panel::{ToolsPanelConfig, ToolsPanelRoot};
use super::widgets::{full_text_tooltip, one_line, section, short_text, SectionState, Tooltip};

const PANEL_WIDTH: f32 = 312.0;
const KEYS_COLUMN_WIDTH: f32 = 134.0;

pub(super) const PLAY_ICON: &str =
    "embedded://bevy_ghx_proc_gen/debug_plugin/tools_panel/icons/play.png";
pub(super) const PAUSE_ICON: &str =
    "embedded://bevy_ghx_proc_gen/debug_plugin/tools_panel/icons/pause.png";
const STEP_ICON: &str = "embedded://bevy_ghx_proc_gen/debug_plugin/tools_panel/icons/step.png";
const RESTART_ICON: &str =
    "embedded://bevy_ghx_proc_gen/debug_plugin/tools_panel/icons/restart.png";

pub(super) fn embed_icons(app: &mut App) {
    embedded_asset!(app, "icons/play.png");
    embedded_asset!(app, "icons/pause.png");
    embedded_asset!(app, "icons/step.png");
    embedded_asset!(app, "icons/restart.png");
}

/// The whole panel.
pub(super) fn panel(keys: &ProcGenKeyBindings, view_mode: GenerationViewMode) -> impl Scene {
    let hide_tooltip = format!("Hide ({})", key_name(keys.toggle_panel));
    let generation = generation_body(keys, view_mode);
    let key_rows = keys_body(keys);
    bsn! {
        #ToolsPanel
        ToolsPanelRoot
        Hovered
        Node {
            position_type: PositionType::Absolute,
            right: px(0),
            top: px(0),
            bottom: px(0),
            width: px(PANEL_WIDTH),
            flex_direction: FlexDirection::Column,
        }
        ThemeBackgroundColor(tokens::PANE_BODY_BG)
        Children [
            @pane_header()
            Node { border_radius: BorderRadius::ZERO, flex_shrink: 0.0 }
            Children [
                @caption("Generation tools")
                --
                Node { flex_grow: 1.0 }
                --
                @FeathersToolButton {
                    @caption: bsn! { @icon(icons::X) },
                    @variant: ButtonVariant::Plain,
                }
                Tooltip({hide_tooltip})
                on(|_: On<Activate>, mut config: ResMut<ToolsPanelConfig>| config.enabled = false)
            ]
            --
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: px(0),
                min_height: px(0),
            }
            Children [
                #body
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    min_height: px(0),
                    row_gap: px(6),
                    padding: UiRect::all(px(6)),
                    overflow: Overflow::scroll_y(),
                }
                ScrollArea
                PanelBody
                Children [
                    @section("Generation", SectionState::Open, state(), generation)
                    Node { flex_shrink: 0.0 }
                    --
                    @section(
                        "Selected cell",
                        SectionState::Open,
                        bsn_list! {}.into(),
                        cell_body(),
                    )
                    Node { flex_shrink: 0.0 }
                    --
                    @section(
                        "Models",
                        SectionState::Open,
                        bsn_list! { @label_small("") PanelText::Rules }.into(),
                        models_body(),
                    )
                    Node { flex_shrink: 0.0 }
                    --
                    @section("Keys", SectionState::Folded, bsn_list! {}.into(), key_rows)
                    Node { flex_shrink: 0.0 }
                ]
                --
                @FeathersScrollbar {
                    @target: #body,
                    @orientation: ControlOrientation::Vertical,
                }
                Node {
                    position_type: PositionType::Absolute,
                    right: px(0),
                    top: px(0),
                    bottom: px(0),
                    width: px(5),
                }
            ]
        ]
    }
}

fn state() -> Box<dyn SceneList> {
    bsn_list! {
        Node { width: px(8), height: px(8), border_radius: BorderRadius::all(px(4)) }
        BackgroundColor
        StateDot
        --
        @label_small("") PanelText::State
    }
    .into()
}

fn row() -> impl Scene {
    bsn! {
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(6),
            min_width: px(0),
        }
    }
}

/// Gives the texts in a widget the look of a label.
fn label_font() -> impl Scene {
    bsn! {
        InheritableThemeTextColor(tokens::TEXT_MAIN)
        InheritableFont { font: fonts::REGULAR, font_size: size::MEDIUM_FONT }
    }
}

fn generation_body(keys: &ProcGenKeyBindings, view_mode: GenerationViewMode) -> Box<dyn SceneList> {
    let run_tooltip = format!("Run or pause ({})", key_name(keys.pause_toggle));
    let step_tooltip = format!("Generate one step ({})", key_name(keys.step));
    let restart_tooltip = "Start again, and keep the painted cells".to_owned();
    let current = ViewModeRow::from(view_mode);
    let view_modes = list_rows_from_strings(
        ViewModeRow::ALL.map(ViewModeRow::name),
        ViewModeRow::ALL.iter().position(|&row| row == current),
    );
    bsn_list! {
        @row()
        Children [
            @FeathersButton {
                @caption: bsn_list! {
                    @icon(PLAY_ICON) RunIcon
                    --
                    @caption("Run") PanelText::Run
                },
                @variant: ButtonVariant::Primary,
            }
            Node { column_gap: px(5) }
            PanelButton::Run
            Tooltip({run_tooltip})
            on(|_: On<Activate>, mut control: ResMut<GenerationControl>| {
                control.status.toggle();
            })
            --
            @FeathersButton {
                @caption: bsn_list! { @icon(STEP_ICON) -- @caption("Step") },
            }
            Node { column_gap: px(5) }
            PanelButton::Step
            Tooltip({step_tooltip})
            on(|_: On<Activate>, mut requests: MessageWriter<GenerationRequest>| {
                requests.write(GenerationRequest::Step);
            })
            --
            @FeathersButton {
                @caption: bsn_list! { @icon(RESTART_ICON) -- @caption("Restart") },
            }
            Node { column_gap: px(5) }
            PanelButton::Restart
            Tooltip({restart_tooltip})
            on(|_: On<Activate>, mut requests: MessageWriter<GenerationRequest>| {
                requests.write(GenerationRequest::Restart);
            })
        ]
        --
        Node {
            height: px(6),
            border_radius: BorderRadius::all(px(3)),
            overflow: Overflow::clip(),
        }
        ThemeBackgroundColor(tokens::SLIDER_BG)
        Children [
            Node { width: percent(0), height: percent(100) }
            ThemeBackgroundColor(tokens::SLIDER_BAR)
            ProgressBar
        ]
        --
        @label_small("") PanelText::Cells
        --
        @row()
        Children [
            @label("View")
            --
            @FeathersSelect { @options: {view_modes} }
            Node { flex_grow: 1.0 }
            ViewModeSelect
            on(content::choose_view_mode)
        ]
        --
        @setting("Skip void cells", SettingSwitch::SkipVoidCells)
        --
        @setting("Pause when done", SettingSwitch::PauseWhenDone)
        --
        @setting("Pause on error", SettingSwitch::PauseOnError)
        --
        @setting("Pause on restart", SettingSwitch::PauseOnRestart)
    }
    .into()
}

fn setting(name: &'static str, switch: SettingSwitch) -> impl Scene {
    bsn! {
        @row()
        Node { justify_content: JustifyContent::SpaceBetween }
        Children [
            @label(name)
            --
            @FeathersToggleSwitch
            ~{switch}
            on(content::change_setting)
        ]
    }
}

fn cell_body() -> Box<dyn SceneList> {
    bsn_list! {
        @row()
        Children [
            @label("") PanelText::Position
            --
            @label_dim("") PanelText::Index
        ]
        --
        @short_text(bsn_list! { @caption("") @one_line() PanelText::Cell }.into())
        // The parent is a column, and the basis would be a height.
        Node { flex_grow: 0.0, flex_basis: Val::Auto }
        @full_text_tooltip()
        @label_font()
    }
    .into()
}

fn models_body() -> Box<dyn SceneList> {
    bsn_list! {
        // The rows scroll, and the scroll bar stays beside them.
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::right(px(12)),
        }
        ListBox
        ModelsBox
        on(models::choose_model)
        Children [
            #rows
            Node {
                flex_direction: FlexDirection::Column,
                min_height: px(0),
                overflow: Overflow::scroll_y(),
            }
            ScrollArea
            ModelsList
            --
            @FeathersScrollbar {
                @target: #rows,
                @orientation: ControlOrientation::Vertical,
            }
            Node {
                position_type: PositionType::Absolute,
                right: px(2),
                top: px(0),
                bottom: px(0),
                width: px(6),
            }
        ]
        --
        // Below the list, so that the rows do not move when the user chooses one.
        @label("") PanelText::Hint
        --
        @row()
        BrushRow
        ThemedText
        @label_font()
        Children [
            @label("Brush:")
            --
            @short_text(bsn_list! { @caption("") @one_line() PanelText::Brush }.into())
            @full_text_tooltip()
            --
            @FeathersButton { @caption: bsn! { @caption("Clear") } }
            on(|_: On<Activate>, mut brush: MessageWriter<BrushEvent>| {
                brush.write(BrushEvent::ClearBrush);
            })
        ]
        --
        Node { flex_direction: FlexDirection::Row, column_gap: px(2), flex_shrink: 0.0 }
        RotationsRow
    }
    .into()
}

fn keys_body(keys: &ProcGenKeyBindings) -> Box<dyn SceneList> {
    let axes = axis_key_names(keys);
    let ways = [keys.prev_cell, keys.next_cell].map(key_name);
    let rows = [
        (key_name(keys.toggle_panel), "Show or hide panel"),
        (key_name(keys.toggle_grids), "Show or hide grids"),
        (key_name(keys.toggle_markers), "Show or hide markers"),
        (key_name(keys.pause_toggle), "Run or pause"),
        (key_name(keys.step), "Generate one step"),
        (key_name(keys.continuous_step), "Steps (view by hand)"),
        ("Click".to_owned(), "Select a cell"),
        (format!("{axes} + {}", ways.join("/")), "Move selection"),
        (axes, "Show cells to paint"),
        (key_name(keys.deselect), "Deselect"),
        (key_name(keys.switch_grid), "Next grid"),
    ];
    let rows: Vec<Box<dyn SceneList>> = rows
        .into_iter()
        .map(|(key, action)| {
            bsn_list! {
                @row()
                Children [
                    Node { width: px(KEYS_COLUMN_WIDTH), flex_shrink: 0.0 }
                    Children [
                        Node {
                            padding: UiRect::horizontal(px(5)),
                            border_radius: BorderRadius::all(px(3)),
                        }
                        ThemeBackgroundColor(tokens::BUTTON_BG)
                        Children [
                            Text(key)
                            TextFont {
                                font: FontSourceTemplate::Handle(fonts::MONO),
                                font_size: size::EXTRA_SMALL_FONT,
                            }
                        ]
                    ]
                    --
                    @label(action)
                ]
            }
            .into()
        })
        .collect();
    Box::new(rows)
}

/// Returns the names of the keys that choose an axis, such as "X/Y/Z".
pub(super) fn axis_key_names(keys: &ProcGenKeyBindings) -> String {
    [keys.cursor_x_axis, keys.cursor_y_axis, keys.cursor_z_axis]
        .map(key_name)
        .join("/")
}

/// Returns the name of a key, as short as on a keyboard.
pub(super) fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    let short_name = ["Arrow", "Key", "Digit"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix));
    match short_name {
        Some(name) => name.to_owned(),
        None if key == KeyCode::Escape => "Esc".to_owned(),
        None => name,
    }
}
