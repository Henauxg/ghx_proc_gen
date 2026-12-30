//! The brush that sets the models of the cells.

use bevy::app::{App, PostUpdate};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Local, Query, Res, ResMut};
use bevy::input::mouse::MouseButton;
use bevy::input::touch::Touches;
use bevy::input::ButtonInput;
#[cfg(feature = "log")]
use bevy::log::warn;
use bevy::platform::collections::HashSet;
use ghx_proc_gen::generator::model::ModelInstance;
use ghx_proc_gen::generator::rules::ModelInfo;
use ghx_proc_gen::generator::{Generator, Persistence};
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::rotation::GridRotation;
use ghx_proc_gen::CellSetError;

use crate::grid_cell::{CursorTarget, GridCell};

use super::generation::{
    handle_generation_done, handle_generation_error, is_failed, ActiveGeneration, ErrorMarkers,
    GenerationControl,
};
use super::picking::{CellOverMessage, CellSelectedMessage};
use super::tools_panel::tools_panel_enabled;

/// Adds what the brush needs for the grids of every coordinate system.
pub(super) fn add_shared_systems(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.init_resource::<EditorContext>()
        .add_message::<BrushEvent>()
        .add_systems(
            PostUpdate,
            (clear_brush_of_other_grid, update_brush).chain(),
        );
}

/// Adds the systems that paint the grids of one coordinate system.
pub(super) fn add_systems<C: CoordinateSystem>(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.add_systems(
        PostUpdate,
        (update_painting_state::<C>, paint::<C>)
            .chain()
            .after(update_brush)
            .run_if(tools_panel_enabled),
    );
}

/// The brush, and whether the user paints with it.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct EditorContext {
    /// The model to paint, or `None` without a brush.
    pub model_brush: Option<ModelBrush>,
    /// Whether the cells under the mouse get the model of the brush.
    pub painting: bool,
}

/// A model to paint, with its rotation.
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

/// Returns whether each cell already has its model, so that there is nothing left to paint.
fn is_finished<C: CoordinateSystem>(generator: &Generator<C>) -> bool {
    generator.cells_left() == 0
}

/// Removes the brush when another generation becomes active, because its rules can be different.
pub fn clear_brush_of_other_grid(
    active_generation: Res<ActiveGeneration>,
    mut previous: Local<Option<Entity>>,
    mut editor_context: ResMut<EditorContext>,
) {
    if *previous == active_generation.0 {
        return;
    }
    if previous.is_some() {
        editor_context.model_brush = None;
    }
    *previous = active_generation.0;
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
/// mouse button or lift their finger, or when the generation is done or failed.
pub fn update_painting_state<C: CoordinateSystem>(
    mut editor_context: ResMut<EditorContext>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    active_generation: Res<ActiveGeneration>,
    generations: Query<(&Generator<C>, Option<&ErrorMarkers>)>,
    mut selected_cells: MessageReader<CellSelectedMessage>,
    cursor_targets: Query<(), With<CursorTarget>>,
) {
    let last_selected = selected_cells.read().last();
    let can_paint = match active_generation.0 {
        Some(entity) => match generations.get(entity) {
            Ok((generator, error_markers)) => !is_finished(generator) && !is_failed(error_markers),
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
/// under the mouse, while the user paints. When this completes the grid, or when no model fits on
/// another cell any more, the generation ends as if the generator did it.
pub fn paint<C: CoordinateSystem>(
    editor_context: Res<EditorContext>,
    active_generation: Res<ActiveGeneration>,
    mut generation_control: ResMut<GenerationControl>,
    mut cells_under_mouse: MessageReader<CellOverMessage>,
    mut clicked_cells: MessageReader<CellSelectedMessage>,
    mut generations: Query<&mut Generator<C>>,
    cursor_targets: Query<(&GridCell, &ChildOf), With<CursorTarget>>,
) {
    let entity = active_generation.0.filter(|_| editor_context.painting);
    let generator = entity.and_then(|entity| generations.get_mut(entity).ok());
    let (Some(brush), Some(entity), Some(mut generator)) =
        (&editor_context.model_brush, entity, generator)
    else {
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
        if grid.parent() != entity || is_finished(&generator) {
            continue;
        }
        let persistence = Persistence::EveryGeneration;
        let result = generator.set_and_propagate(cell_index, brush.instance, persistence);
        match result {
            Ok(_) if is_finished(&generator) => {
                handle_generation_done(&mut generation_control, &generator, entity, 1);
            }
            Ok(_) => (),
            Err(CellSetError::GenerationError(error)) => {
                handle_generation_error(&mut generation_control, &generator, entity, error);
                return;
            }
            Err(_error) => {
                #[cfg(feature = "log")]
                warn!(
                    "Cannot give the model {} to the cell {cell_index}: {_error}",
                    brush.instance
                );
            }
        }
    }
}
