//! The list of the models that fit on the selected cell, and the rotations of the brush.

use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::observer::On;
use bevy::ecs::query::{Has, With};
use bevy::ecs::system::{Commands, Local, Query, Res};
use bevy::feathers::controls::{ButtonVariant, FeathersButton, FeathersListRow};
use bevy::feathers::display::{caption, label_small};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::{bsn, bsn_list, Scene, SceneList};
use bevy::scene::on;
use bevy::ui::{px, ComputedNode, Display, InteractionDisabled, Node, Selected, UiRect};
use bevy::ui_widgets::{Activate, ValueChange};
use ghx_proc_gen::generator::model::ModelInstance;
use ghx_proc_gen::generator::ModelVariations;
use ghx_proc_gen::ghx_grid::rotation::GridRotation;

use crate::debug_plugin::cursor::{CursorInfo, SelectCursor};
use crate::debug_plugin::editor::{BrushEvent, EditorContext, ModelBrush};

use super::content::{rotation_name, GenerationSummary};
use super::widgets::{one_line, short_text, Tooltip};

/// Marks the parent of the rows.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct ModelsList;

/// Marks the parent of the list and its scroll bar.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct ModelsBox;

/// Marks the part of the panel that contains the sections, and scrolls if they are too high.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct PanelBody;

/// The list of the models can always get this height. If the window is too small for it, the panel
/// scrolls.
const LIST_MIN_HEIGHT: f32 = 120.0;

/// Gives the list of the models the height that the rest of the panel does not use.
pub(super) fn limit_list_height(
    bodies: Query<&ComputedNode, With<PanelBody>>,
    mut boxes: Query<(&ComputedNode, &mut Node), With<ModelsBox>>,
) {
    let (Ok(body), Ok((list, mut node))) = (bodies.single(), boxes.single_mut()) else {
        return;
    };
    let height_of_rest = body.content_size().y - list.size().y;
    let available = (body.size().y - height_of_rest) * body.inverse_scale_factor();
    let max_height = px(available.floor().max(LIST_MIN_HEIGHT));
    if node.max_height != max_height {
        node.max_height = max_height;
    }
}

/// The model of a row, by its place in [`CursorInfo::models_variations`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ModelRow(usize);

/// What the rows show.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ShownModels {
    list: Option<Entity>,
    models: Vec<ModelVariations>,
    is_over: bool,
}

/// Replaces the rows when other models fit on the selected cell, or when the painting stops.
pub(super) fn update_rows(
    mut commands: Commands,
    mut shown: Local<ShownModels>,
    summary: Res<GenerationSummary>,
    lists: Query<Entity, With<ModelsList>>,
    mut boxes: Query<&mut Node, With<ModelsBox>>,
    selection: Query<&CursorInfo, With<SelectCursor>>,
) {
    use bevy::scene::EntityCommandsSceneExt;

    let Ok(list) = lists.single() else {
        return;
    };
    let models = selection
        .single()
        .map_or(&[][..], |info| info.models_variations.as_slice());
    let is_over = summary.is_over();
    if shown.list == Some(list) && shown.models == models && shown.is_over == is_over {
        return;
    }
    for mut node in &mut boxes {
        node.display = display_unless(models.is_empty());
    }
    *shown = ShownModels {
        list: Some(list),
        models: models.to_vec(),
        is_over,
    };
    let rows: Vec<Box<dyn SceneList>> = models
        .iter()
        .enumerate()
        .map(|(index, model)| model_row(index, model, is_over))
        .collect();
    commands
        .entity(list)
        .despawn_related::<Children>()
        .queue_spawn_related_scenes::<Children>(rows);
}

/// An empty row would leave a gap.
fn display_unless(is_empty: bool) -> Display {
    if is_empty {
        Display::None
    } else {
        Display::Flex
    }
}

fn model_row(index: usize, model: &ModelVariations, is_disabled: bool) -> Box<dyn SceneList> {
    let name = model.info.name.to_string();
    let count = model.rotations.len();
    let rotations = if count == 1 {
        String::new()
    } else {
        format!("{count} rotations")
    };
    let weight = (model.info.weight * 1000.0).round() / 1000.0;
    let tooltip = format!("{name}, weight {weight}");
    bsn_list! {
        @FeathersListRow
        Node { flex_shrink: 0.0, column_gap: px(8) }
        ModelRow({index})
        Tooltip({tooltip})
        @disabled(is_disabled)
        Children [
            @short_text(bsn_list! { @caption(name) @one_line() }.into())
            --
            @label_small(rotations)
        ]
    }
    .into()
}

fn disabled(is_disabled: bool) -> impl Scene {
    is_disabled.then_some(bsn! { InteractionDisabled })
}

pub(super) fn choose_model(
    change: On<ValueChange<Entity>>,
    rows: Query<&ModelRow>,
    selection: Query<&CursorInfo, With<SelectCursor>>,
    mut brush_events: MessageWriter<BrushEvent>,
) {
    let (Ok(row), Ok(info)) = (rows.get(change.value), selection.single()) else {
        return;
    };
    let Some(model) = info.models_variations.get(row.0) else {
        return;
    };
    let Some(&rotation) = model.rotations.first() else {
        return;
    };
    brush_events.write(BrushEvent::UpdateBrush(ModelBrush {
        info: model.info.clone(),
        instance: ModelInstance {
            model_index: model.index,
            rotation,
        },
    }));
}

/// Marks the row of the brush's model as selected.
pub(super) fn update_selected_row(
    mut commands: Commands,
    summary: Res<GenerationSummary>,
    editor: Res<EditorContext>,
    selection: Query<&CursorInfo, With<SelectCursor>>,
    rows: Query<(Entity, &ModelRow, Has<Selected>)>,
) {
    let brush = editor.model_brush.as_ref().filter(|_| !summary.is_over());
    let Ok(info) = selection.single() else {
        return;
    };
    for (entity, row, is_selected) in &rows {
        let model = info.models_variations.get(row.0);
        let is_brush = model
            .zip(brush)
            .is_some_and(|(model, brush)| model.index == brush.instance.model_index);
        if is_brush && !is_selected {
            commands.entity(entity).insert(Selected);
        } else if !is_brush && is_selected {
            commands.entity(entity).remove::<Selected>();
        }
    }
}

/// Marks the parent of the buttons that turn the brush.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct RotationsRow;

/// What the buttons that turn the brush show.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ShownRotations {
    row: Option<Entity>,
    rotations: Vec<GridRotation>,
}

/// Shows a button for each rotation of the brush's model that fits on the selected cell, if there
/// are several.
pub(super) fn update_rotations(
    mut commands: Commands,
    mut shown: Local<ShownRotations>,
    summary: Res<GenerationSummary>,
    editor: Res<EditorContext>,
    mut rows: Query<(Entity, &mut Node), With<RotationsRow>>,
    selection: Query<&CursorInfo, With<SelectCursor>>,
) {
    use bevy::scene::EntityCommandsSceneExt;

    let Ok((row, mut node)) = rows.single_mut() else {
        return;
    };
    let brush = editor.model_brush.as_ref().filter(|_| !summary.is_over());
    let model = brush.and_then(|brush| {
        let models = &selection.single().ok()?.models_variations;
        models
            .iter()
            .find(|model| model.index == brush.instance.model_index)
            .filter(|model| model.rotations.len() > 1)
    });
    let new = ShownRotations {
        row: Some(row),
        rotations: model.map_or_else(Vec::new, |model| model.rotations.clone()),
    };
    if *shown == new {
        return;
    }
    node.display = display_unless(new.rotations.is_empty());
    let last = new.rotations.len().saturating_sub(1);
    let buttons: Vec<Box<dyn SceneList>> = new
        .rotations
        .iter()
        .enumerate()
        .map(|(index, &rotation)| {
            let corners = match index {
                0 => RoundedCorners::Left,
                _ if index == last => RoundedCorners::Right,
                _ => RoundedCorners::None,
            };
            rotation_button(rotation, corners)
        })
        .collect();
    commands
        .entity(row)
        .despawn_related::<Children>()
        .queue_spawn_related_scenes::<Children>(buttons);
    *shown = new;
}

/// Highlights the button of the brush's rotation.
pub(super) fn update_selected_rotation(
    editor: Res<EditorContext>,
    mut buttons: Query<(&RotationButton, &mut ButtonVariant)>,
) {
    use bevy::ecs::change_detection::DetectChangesMut;

    let current = editor
        .model_brush
        .as_ref()
        .map(|brush| brush.instance.rotation);
    for (button, mut variant) in &mut buttons {
        variant.set_if_neq(ButtonVariant::selected(current == Some(button.0)));
    }
}

/// The rotation that a button gives to the brush.
#[derive(Component, Clone, Copy)]
pub(super) struct RotationButton(GridRotation);

fn rotation_button(rotation: GridRotation, corners: RoundedCorners) -> Box<dyn SceneList> {
    let name = rotation_name(rotation);
    bsn_list! {
        @FeathersButton {
            @caption: bsn! { @caption(name) },
            @corners: {corners},
        }
        ~{RotationButton(rotation)}
        Node { flex_grow: 1.0, flex_basis: px(0), padding: UiRect::horizontal(px(4)) }
        on(move |_: On<Activate>, mut brush_events: MessageWriter<BrushEvent>| {
            brush_events.write(BrushEvent::UpdateRotation(rotation));
        })
    }
    .into()
}
