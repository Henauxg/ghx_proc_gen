//! An editor that sets the models of the cells.

use bevy::app::App;
use bevy::ecs::error::Result;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::input::mouse::MouseButton;
use bevy::input::touch::Touches;
use bevy::input::ButtonInput;
#[cfg(feature = "log")]
use bevy::log::warn;
use bevy::platform::collections::HashSet;
use bevy_egui::egui::{self, Color32, Pos2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use ghx_proc_gen::generator::model::ModelInstance;
use ghx_proc_gen::generator::rules::ModelInfo;
use ghx_proc_gen::generator::{Generator, ModelVariations, Persistence};
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use ghx_proc_gen::ghx_grid::rotation::GridRotation;

use crate::grid_cell::{CursorTarget, GridCell};

use super::cursor::{Cursor, CursorInfo, SelectCursor};
use super::generation::ActiveGeneration;
use super::picking::{CellOverMessage, CellSelectedMessage};

/// Adds what the editor needs for the grids of every coordinate system.
pub(super) fn add_shared_systems(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.init_resource::<EditorConfig>()
        .init_resource::<EditorContext>()
        .add_message::<BrushEvent>()
        .add_systems(EguiPrimaryContextPass, update_brush.run_if(editor_enabled));
}

/// Adds the systems that show and paint the grids of one coordinate system.
pub(super) fn add_systems<C: CoordinateSystem>(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.add_systems(
        EguiPrimaryContextPass,
        (
            draw_edition_panel::<C>.before(update_brush),
            (update_painting_state::<C>, paint::<C>)
                .chain()
                .after(update_brush),
        )
            .run_if(editor_enabled),
    );
}

/// The settings of the editor.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorConfig {
    /// Whether the editor is shown and can paint.
    pub enabled: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// What the editor does.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct EditorContext {
    /// The model that the editor paints.
    pub model_brush: Option<ModelBrush>,
    /// Whether the cells under the mouse get the model of the brush.
    pub painting: bool,
}

/// A model that the editor can paint.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelBrush {
    /// The weight and the name of the model.
    pub info: ModelInfo,
    /// The model with its rotation.
    pub instance: ModelInstance,
}

/// A change of the brush.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum BrushEvent {
    /// Removes the brush.
    ClearBrush,
    /// Chooses another brush.
    UpdateBrush(ModelBrush),
    /// Turns the model of the brush.
    UpdateRotation(GridRotation),
}

/// Returns whether the editor is enabled, as a condition for systems.
#[must_use]
pub fn editor_enabled(editor_config: Res<EditorConfig>) -> bool {
    editor_config.enabled
}

/// Enables or disables the editor.
pub fn toggle_editor(mut editor_config: ResMut<EditorConfig>) {
    editor_config.enabled = !editor_config.enabled;
}

/// Returns whether each cell already has its model, so that there is nothing left to paint.
fn is_finished<C: CoordinateSystem>(generator: &Generator<C, RegularGrid<C>>) -> bool {
    generator.cells_left() == 0
}

/// Draws the window of the editor.
///
/// # Errors
///
/// Returns an error if there is no window with an egui context.
pub fn draw_edition_panel<C: CoordinateSystem>(
    editor_context: Res<EditorContext>,
    mut contexts: EguiContexts,
    active_generation: Res<ActiveGeneration>,
    mut brush_events: MessageWriter<BrushEvent>,
    generations: Query<&Generator<C, RegularGrid<C>>>,
    selection_cursor: Query<(&Cursor, &CursorInfo), With<SelectCursor>>,
) -> Result {
    let Some(active_generation) = active_generation.0 else {
        return Ok(());
    };
    let Ok(generator) = generations.get(active_generation) else {
        return Ok(());
    };
    let Ok((cursor, cursor_info)) = selection_cursor.single() else {
        return Ok(());
    };
    let brush = editor_context.model_brush.as_ref();

    egui::Window::new("Edition panel")
        .default_pos(Pos2::new(10.0, 300.0))
        .show(contexts.ctx_mut()?, |ui| {
            draw_rules_and_selection(ui, generator, cursor, cursor_info);
            ui.separator();
            if is_finished(generator) {
                ui.label("🖊 Painting is off: every cell has its model");
            }
            ui.add_enabled_ui(!is_finished(generator), |ui| {
                draw_brush(ui, brush, &mut brush_events);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for model in &cursor_info.models_variations {
                        draw_model(ui, model, brush, &mut brush_events);
                    }
                });
            });
        });
    Ok(())
}

fn draw_rules_and_selection<C: CoordinateSystem>(
    ui: &mut egui::Ui,
    generator: &Generator<C, RegularGrid<C>>,
    cursor: &Cursor,
    cursor_info: &CursorInfo,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label("📖 Rules:");
        let rules = generator.rules();
        let text = format!(
            "{} models ({} variations)",
            rules.original_models_count(),
            rules.models_count(),
        );
        ui.colored_label(Color32::WHITE, text);
    });
    let Some(cell) = &cursor.0 else {
        ui.label("⭕ No selected cell");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label("⭕ Selected cell: ");
        let text = format!(
            "{{{}}}, {} possible models ({} variations)",
            cell.position,
            cursor_info.models_variations.len(),
            cursor_info.total_models_count,
        );
        ui.colored_label(Color32::WHITE, text);
    });
}

fn draw_brush(
    ui: &mut egui::Ui,
    brush: Option<&ModelBrush>,
    brush_events: &mut MessageWriter<BrushEvent>,
) {
    let Some(brush) = brush else {
        ui.label("🖊 No brush selected");
        return;
    };
    ui.horizontal(|ui| {
        ui.label("🖊 Current brush: ");
        let text = format!("{}, {}", brush.info.name, brush.instance);
        ui.colored_label(Color32::WHITE, text);
        if ui.button("Clear").clicked() {
            brush_events.write(BrushEvent::ClearBrush);
        }
    });
}

/// Draws a button for a model, and buttons for its rotations if the brush has this model.
fn draw_model(
    ui: &mut egui::Ui,
    model: &ModelVariations,
    brush: Option<&ModelBrush>,
    brush_events: &mut MessageWriter<BrushEvent>,
) {
    let brush = brush.filter(|brush| brush.instance.model_index == model.index);
    let rotation_count = model.rotations.len();
    ui.horizontal(|ui| {
        let count = if rotation_count == 1 {
            String::new()
        } else {
            format!(" ({rotation_count})")
        };
        let button = ui
            .selectable_label(brush.is_some(), format!("▶ {}{count}", model.info.name))
            .on_hover_text(format!(
                "{rotation_count} possible rotations, weight: {}",
                model.info.weight
            ));
        if let Some(&rotation) = model.rotations.first().filter(|_| button.clicked()) {
            brush_events.write(BrushEvent::UpdateBrush(ModelBrush {
                info: model.info.clone(),
                instance: ModelInstance {
                    model_index: model.index,
                    rotation,
                },
            }));
        }
        let Some(brush) = brush else {
            return;
        };
        for &rotation in &model.rotations {
            let text = format!("{}°", rotation.rad().to_degrees().round());
            let is_selected = rotation == brush.instance.rotation;
            if ui.selectable_label(is_selected, text).clicked() {
                brush_events.write(BrushEvent::UpdateRotation(rotation));
            }
        }
    });
}

/// Applies each [`BrushEvent`] to the brush.
pub fn update_brush(
    mut editor_context: ResMut<EditorContext>,
    mut brush_events: MessageReader<BrushEvent>,
) {
    for event in brush_events.read() {
        match event {
            BrushEvent::ClearBrush => editor_context.model_brush = None,
            BrushEvent::UpdateBrush(new_brush) => {
                editor_context.model_brush = Some(new_brush.clone());
            }
            BrushEvent::UpdateRotation(new_rotation) => {
                if let Some(brush) = editor_context.model_brush.as_mut() {
                    brush.instance.rotation = *new_rotation;
                }
            }
        }
    }
}

/// Starts to paint when the user clicks on a [`CursorTarget`], and stops when they release the
/// mouse button or lift their finger, or when every cell has its model.
pub fn update_painting_state<C: CoordinateSystem>(
    mut editor_context: ResMut<EditorContext>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    active_generation: Res<ActiveGeneration>,
    generations: Query<&Generator<C, RegularGrid<C>>>,
    mut selected_cells: MessageReader<CellSelectedMessage>,
    cursor_targets: Query<(), With<CursorTarget>>,
) {
    let last_selected = selected_cells.read().last();
    let can_paint = match active_generation.0 {
        Some(entity) => match generations.get(entity) {
            Ok(generator) => !is_finished(generator),
            // The system of its coordinate system updates the state.
            Err(_) => return,
        },
        None => false,
    };
    // The user can press and release the button in the same frame.
    let is_clicked = last_selected.is_some_and(|cell| cursor_targets.contains(cell.0));
    let is_pressed = buttons.pressed(MouseButton::Left) || touches.iter().next().is_some();
    let continues = editor_context.painting && is_pressed;
    editor_context.painting =
        can_paint && editor_context.model_brush.is_some() && (is_clicked || continues);
}

/// Gives the model of the brush to the [`CursorTarget`] cells that the user clicked or that are
/// under the mouse, while the editor paints.
pub fn paint<C: CoordinateSystem>(
    editor_context: Res<EditorContext>,
    active_generation: Res<ActiveGeneration>,
    mut cells_under_mouse: MessageReader<CellOverMessage>,
    mut clicked_cells: MessageReader<CellSelectedMessage>,
    mut generations: Query<&mut Generator<C, RegularGrid<C>>>,
    cursor_targets: Query<(&GridCell, &ChildOf), With<CursorTarget>>,
) {
    let entity = active_generation.0.filter(|_| editor_context.painting);
    let generator = entity.and_then(|entity| generations.get_mut(entity).ok());
    let (Some(brush), Some(mut generator)) = (&editor_context.model_brush, generator) else {
        cells_under_mouse.clear();
        clicked_cells.clear();
        return;
    };

    let clicked_cells = clicked_cells.read().map(|cell| cell.0);
    let cells_under_mouse = cells_under_mouse.read().map(|cell| cell.0);
    let cells = clicked_cells.chain(cells_under_mouse);
    let mut painted_cells = HashSet::new();
    for cell in cells {
        // The mouse can also be over the cell that the user clicks.
        if !painted_cells.insert(cell) {
            continue;
        }
        let Ok((&GridCell(cell_index), grid)) = cursor_targets.get(cell) else {
            continue;
        };
        if Some(grid.parent()) != entity || is_finished(&generator) {
            continue;
        }
        let persistence = Persistence::EveryGeneration;
        let result = generator.set_and_propagate(cell_index, brush.instance, persistence);
        if let Err(_error) = result {
            #[cfg(feature = "log")]
            warn!(
                "Cannot give the model {} to the cell {cell_index}: {_error}",
                brush.instance
            );
        }
    }
}
