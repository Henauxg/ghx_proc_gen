//! The cursors that follow the mouse.

use std::fmt::Debug;
use std::ops::Deref;

use bevy::app::{App, PostUpdate, Startup, Update};
use bevy::asset::{Assets, Handle, RenderAssetUsages};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::event::EntityEvent;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::lifecycle::Add;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::observer::On;
use bevy::ecs::query::{Changed, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Local, Query, Res, ResMut};
use bevy::input::keyboard::KeyCode;
use bevy::input::ButtonInput;
use bevy::light::NotShadowCaster;
use bevy::material::AlphaMode;
use bevy::math::{Vec2, Vec3};
use bevy::mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::picking::events::{PointerOut, PointerOver, PointerPress};
use bevy::picking::pointer::PointerButton;
use bevy::picking::Pickable;
use bevy::prelude::{Deref, DerefMut};
use bevy::sprite::Sprite;
use bevy::transform::components::Transform;
use bevy::ui::widget::TextUiWriter;
use bevy::ui::UiSystems;
use bevy::utils::default;
use bevy_ghx_grid::debug_plugin::markers::MarkerDespawnEvent;
use bevy_ghx_grid::debug_plugin::view::{DebugGridView, DebugGridView2d, DebugGridView3d};
use ghx_proc_gen::generator::Generator;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::grid::GridIndex;
use ghx_proc_gen::ghx_grid::layout::GridLayout;
use ghx_proc_gen::ghx_grid::position::{GridDelta, GridPosition};
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

use crate::events::GenerationResetEvent;
use crate::grid_cell::{CursorTarget, GridCell};
use crate::named_observer::add_named_observer;

use super::cursor::{
    self, Cursor, CursorAxis, CursorBehavior, CursorInfo, CursorMarkerSettings, CursorsPanelText,
    SelectCursor, SelectionCursorMarkerSettings, TargetedCell,
};
use super::generation::ActiveGeneration;
use super::plugin::{CursorUiMode, ProcGenKeyBindings};

/// Adds what the mouse needs on the grids of every coordinate system.
pub(super) fn add_shared_systems(app: &mut App, cursor_ui_mode: CursorUiMode) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.init_resource::<CursorTargetAssets>()
        .init_resource::<OverCursorMarkerSettings>()
        .add_message::<CellOverMessage>()
        .add_message::<CellOutMessage>()
        .add_message::<CellSelectedMessage>()
        .add_systems(
            Startup,
            (
                setup_picking_assets,
                cursor::setup_cursor::<OverCursor>.after(cursor::setup_cursors_overlays),
            ),
        )
        .add_systems(Update, picking_remove_previous_over_cursor);
    add_named_observer!(insert_cursor_picking_handlers_on_grid_cells, app);
    add_named_observer!(update_over_cursor_on_generation_reset, app);

    if cursor_ui_mode == CursorUiMode::Panel {
        app.add_systems(
            PostUpdate,
            update_over_cursor_panel_text.before(UiSystems::Content),
        );
    }
}

/// Adds the systems that handle the mouse on the grids of one coordinate system.
pub(super) fn add_systems<C: CoordinateSystem>(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.add_systems(
        Update,
        (
            // After a click on a target, the editor needs this target until the end of the frame.
            update_cursor_targets_cells::<C>.before(picking_remove_previous_over_cursor),
            (
                picking_update_cursors_position::<
                    C,
                    OverCursorMarkerSettings,
                    OverCursor,
                    CellOverMessage,
                >,
                picking_update_cursors_position::<
                    C,
                    SelectionCursorMarkerSettings,
                    SelectCursor,
                    CellSelectedMessage,
                >,
            )
                .chain()
                .after(picking_remove_previous_over_cursor)
                // Otherwise, the user interface can show a cell one frame too late.
                .before(cursor::update_cursors_info_on_cursors_changes::<C>),
        ),
    );
}

/// The color of the marker on the cell under the mouse.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct OverCursorMarkerSettings(pub Color);

impl Default for OverCursorMarkerSettings {
    fn default() -> Self {
        Self(Color::srgb(0.85, 0.85, 0.73))
    }
}

impl CursorMarkerSettings for OverCursorMarkerSettings {
    fn color(&self) -> Color {
        self.0
    }
}

/// Marks the cursor on the cell under the mouse.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct OverCursor;

impl CursorBehavior for OverCursor {
    fn updates_active_generation() -> bool {
        false
    }
}

/// The mouse is now over the entity of this cell.
#[derive(Message, Deref, DerefMut, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellOverMessage(pub Entity);

impl From<Entity> for CellOverMessage {
    fn from(target: Entity) -> Self {
        Self(target)
    }
}

/// The mouse is no longer over the entity of this cell.
#[derive(Message, Deref, DerefMut, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellOutMessage(pub Entity);

impl From<Entity> for CellOutMessage {
    fn from(target: Entity) -> Self {
        Self(target)
    }
}

/// The user clicked on the entity of this cell.
#[derive(Message, Deref, DerefMut, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSelectedMessage(pub Entity);

impl From<Entity> for CellSelectedMessage {
    fn from(target: Entity) -> Self {
        Self(target)
    }
}

/// Makes each new cell send the messages [`CellOverMessage`], [`CellOutMessage`] and
/// [`CellSelectedMessage`].
pub fn insert_cursor_picking_handlers_on_grid_cells(
    new_cell: On<Add<GridCell>>,
    mut commands: Commands,
) {
    commands
        .entity(new_cell.event().entity)
        .insert(Pickable::default())
        .observe(retransmit_event::<PointerOver, CellOverMessage>)
        .observe(retransmit_event::<PointerOut, CellOutMessage>)
        .observe(
            |pressed: On<PointerPress>,
             mut selection_events: MessageWriter<CellSelectedMessage>| {
                if pressed.event().button == PointerButton::Primary {
                    selection_events.write(CellSelectedMessage(pressed.event().entity));
                }
            },
        );
}

fn retransmit_event<E: EntityEvent + Clone + Debug, M: Message + From<Entity>>(
    pointer_event: On<E>,
    mut messages: MessageWriter<M>,
) {
    messages.write(M::from(pointer_event.event().event_target()));
}

/// Shows the information about the cell under the mouse in the panel.
///
/// If you add this system yourself, run it in [`PostUpdate`] before [`UiSystems::Content`], so that
/// the text appears in the same frame.
pub fn update_over_cursor_panel_text(
    writer: TextUiWriter,
    cursors_panel_text: Query<Entity, With<CursorsPanelText>>,
    updated_cursors: Query<(&CursorInfo, &Cursor), (Changed<CursorInfo>, With<OverCursor>)>,
) {
    if let Ok((cursor_info, cursor)) = updated_cursors.single() {
        let cell = cursor.0.as_ref();
        let text = cell.map(|cell| {
            let info = cursor::cursor_info_to_string(cell, cursor_info);
            format!("Hovered:\n{info}")
        });
        let section = cursor::OVER_CURSOR_SECTION_INDEX;
        cursor::set_panel_text(
            writer,
            cursors_panel_text,
            section,
            text.unwrap_or_default(),
        );
    }
}

/// Removes the cursor under the mouse if its grid starts again. The cell is despawned, so there is
/// no [`CellOutMessage`].
pub fn update_over_cursor_on_generation_reset(
    reset: On<GenerationResetEvent>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    mut over_cursor: Query<&mut Cursor, With<OverCursor>>,
) {
    let Ok(mut cursor) = over_cursor.single_mut() else {
        return;
    };
    if cursor.0.is_some_and(|cell| cell.grid == reset.event().0) {
        cursor::clear_cursor(&mut cursor, &mut marker_events);
    }
}

/// Moves a cursor to the cell of the last message.
///
/// If you add this system yourself, run it before
/// [`update_cursors_info_on_cursors_changes`](cursor::update_cursors_info_on_cursors_changes).
pub fn picking_update_cursors_position<
    C: CoordinateSystem,
    S: CursorMarkerSettings,
    B: CursorBehavior,
    M: Message + Deref<Target = Entity>,
>(
    mut commands: Commands,
    marker_settings: Res<S>,
    mut active_generation: ResMut<ActiveGeneration>,
    mut messages: MessageReader<M>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    grid_cells: Query<(&GridCell, &ChildOf)>,
    mut cursor: Query<&mut Cursor, With<B>>,
    generations: Query<&RegularGrid<C>, With<Generator<C, RegularGrid<C>>>>,
) {
    let Some(message) = messages.read().last() else {
        return;
    };
    let Ok(mut cursor) = cursor.single_mut() else {
        return;
    };
    let Ok((&GridCell(cell_index), grid_entity)) = grid_cells.get(**message) else {
        return;
    };
    let grid_entity = grid_entity.parent();
    let is_same_cell = |cell: TargetedCell| cell.grid == grid_entity && cell.index == cell_index;
    if cursor.0.is_some_and(is_same_cell) {
        return;
    }
    let Ok(grid) = generations.get(grid_entity) else {
        return;
    };

    if B::updates_active_generation() {
        active_generation.0 = Some(grid_entity);
    }
    cursor::clear_cursor(&mut cursor, &mut marker_events);
    cursor.0 = cursor::spawn_marker_and_create_cursor(
        &mut commands,
        grid_entity,
        grid,
        cell_index,
        marker_settings.color(),
    );
}

/// Removes the cursor under the mouse when the mouse leaves its cell.
pub fn picking_remove_previous_over_cursor(
    mut out_messages: MessageReader<CellOutMessage>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    cells: Query<&GridCell>,
    mut over_cursor: Query<&mut Cursor, With<OverCursor>>,
) {
    let Some(message) = out_messages.read().last() else {
        return;
    };
    let Ok(mut cursor) = over_cursor.single_mut() else {
        return;
    };
    let Ok(&GridCell(cell_index)) = cells.get(**message) else {
        return;
    };
    if cursor.0.is_some_and(|cell| cell.index == cell_index) {
        cursor::clear_cursor(&mut cursor, &mut marker_events);
    }
}

/// How the [`CursorTarget`] cells look.
#[derive(Resource, Clone, Debug)]
pub struct CursorTargetAssets {
    color: Color,
    /// The size of a target, compared to its cell.
    scale: f32,
    material_3d: Handle<StandardMaterial>,
}

impl Default for CursorTargetAssets {
    fn default() -> Self {
        Self {
            color: Color::srgba(1.0, 1.0, 1.0, 0.15),
            scale: 0.9,
            material_3d: Handle::default(),
        }
    }
}

/// Creates the material of the [`CursorTargetAssets`].
pub fn setup_picking_assets(
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
    mut cursor_target_assets: ResMut<CursorTargetAssets>,
) {
    cursor_target_assets.material_3d = standard_materials.add(StandardMaterial {
        base_color: cursor_target_assets.color,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
}

/// The selected cell and the axis for which there are [`CursorTarget`] cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ActiveCursorTargets {
    /// The axis whose key is pressed.
    pub axis: CursorAxis,
    /// The entity of the grid.
    pub grid: Entity,
    /// The selected cell.
    pub from_cell: GridIndex,
}

/// Shows [`CursorTarget`] cells while the key of an axis is pressed, so that the user can point at
/// cells that have no model yet: those in line with the selected cell on this axis, and those of
/// the plane across this axis.
///
/// With a [`DebugGridView2d`], they are the column and the row of the selected cell for X and Y,
/// and its whole layer for Z.
pub fn update_cursor_targets_cells<C: CoordinateSystem>(
    mut active_targets: Local<Option<ActiveCursorTargets>>,
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    cursor_target_assets: Res<CursorTargetAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    key_bindings: Res<ProcGenKeyBindings>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    selection_cursor: Query<&Cursor, With<SelectCursor>>,
    mut over_cursor: Query<&mut Cursor, (With<OverCursor>, Without<SelectCursor>)>,
    grids_3d: Query<(&RegularGrid<C>, &DebugGridView), With<DebugGridView3d>>,
    grids_2d: Query<
        (&RegularGrid<C>, &DebugGridView),
        (With<DebugGridView2d>, Without<DebugGridView3d>),
    >,
    cursor_targets: Query<(Entity, &ChildOf), With<CursorTarget>>,
) {
    let selected_cell = selection_cursor.single().ok().and_then(|cursor| cursor.0);
    // The selected grid can have another coordinate system.
    let selected_cell =
        selected_cell.filter(|cell| grids_3d.contains(cell.grid) || grids_2d.contains(cell.grid));
    let axis = CursorAxis::pressed(&keys, &key_bindings);
    let new_targets = axis.zip(selected_cell).map(|(axis, cell)| {
        let targets = ActiveCursorTargets {
            axis,
            grid: cell.grid,
            from_cell: cell.index,
        };
        (targets, cell)
    });
    let is_same = *active_targets == new_targets.map(|(targets, _)| targets);
    if is_same {
        return;
    }

    if let Some(ActiveCursorTargets { grid, .. }) = *active_targets {
        for (cursor_target, parent) in &cursor_targets {
            if parent.parent() == grid {
                commands.entity(cursor_target).despawn();
            }
        }
        // There is no `CellOutMessage` for a despawned cell.
        if let Ok(mut over_cursor) = over_cursor.single_mut() {
            if over_cursor.0.is_some_and(|cell| cell.grid == grid) {
                cursor::clear_cursor(&mut over_cursor, &mut marker_events);
            }
        }
    }
    *active_targets = new_targets.map(|(targets, _)| targets);

    let Some((targets, cell)) = new_targets else {
        return;
    };
    if let Ok((grid, view)) = grids_3d.get(cell.grid) {
        let layout = view.layout();
        let mesh = meshes.add(cell_mesh::<C>(&layout, cursor_target_assets.scale));
        for (index, target) in target_cells(grid, |target| is_target_3d(targets.axis, cell, target))
        {
            let centre = Vec3::from(layout.cell_centre(grid, target));
            commands.spawn((
                GridCell(index),
                CursorTarget,
                NotShadowCaster,
                Transform::from_translation(centre),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(cursor_target_assets.material_3d.clone()),
                ChildOf(cell.grid),
            ));
        }
    } else if let Ok((grid, view)) = grids_2d.get(cell.grid) {
        let layout = view.layout();
        let size = sprite_size::<C>(&layout) * cursor_target_assets.scale;
        for (index, target) in target_cells(grid, |target| is_target_2d(targets.axis, cell, target))
        {
            let mut centre = Vec3::from(layout.cell_centre(grid, target));
            // In front of the models of the cell
            centre.z += view.cell_size.z;
            commands.spawn((
                GridCell(index),
                CursorTarget,
                Transform::from_translation(centre),
                Sprite::from_color(cursor_target_assets.color, size),
                ChildOf(cell.grid),
            ));
        }
    }
}

fn target_cells<'grid, C: CoordinateSystem>(
    grid: &'grid RegularGrid<C>,
    is_target: impl Fn(GridPosition) -> bool + 'grid,
) -> impl Iterator<Item = (GridIndex, GridPosition)> + 'grid {
    let cells = grid
        .indexes()
        .filter_map(|index| Some((index, grid.pos_from_index(index)?)));
    cells.filter(move |&(_, position)| is_target(position))
}

fn is_target_3d(axis: CursorAxis, selected: TargetedCell, target: GridPosition) -> bool {
    let selected = selected.position;
    let is_same_x = target.x == selected.x;
    let is_same_y = target.y == selected.y;
    let is_same_z = target.z == selected.z;
    match axis {
        CursorAxis::X => is_same_x || (is_same_y && is_same_z),
        CursorAxis::Y => is_same_y || (is_same_x && is_same_z),
        CursorAxis::Z => is_same_z || (is_same_x && is_same_y),
    }
}

fn is_target_2d(axis: CursorAxis, selected: TargetedCell, target: GridPosition) -> bool {
    let selected = selected.position;
    let is_in_layer = target.z == selected.z;
    match axis {
        CursorAxis::X | CursorAxis::Y => {
            is_in_layer && (target.x == selected.x || target.y == selected.y)
        }
        CursorAxis::Z => is_in_layer,
    }
}

/// Returns the shape of a cell, around its centre.
fn cell_mesh<C: CoordinateSystem>(layout: &GridLayout, scale: f32) -> Mesh {
    let system = C::default();
    let cell = GridPosition::default();
    let height = Vec3::from(layout.offset::<C>(cell, system.delta(cell, system.up(), 1)));
    let half_height = height / 2.0;
    let corners: Vec<Vec3> = layout
        .cell_corners::<C>()
        .into_iter()
        .map(Vec3::from)
        .collect();
    let next_corners = corners.iter().cycle().skip(1);

    // The corners of a triangle are counter-clockwise, seen from the outside.
    let mut points = Vec::new();
    for (&corner, &next) in corners.iter().zip(next_corners) {
        let [bottom, next_bottom] = [corner, next].map(|corner| corner - half_height);
        let [top, next_top] = [corner, next].map(|corner| corner + half_height);
        points.extend([half_height, top, next_top]);
        points.extend([-half_height, next_bottom, bottom]);
        points.extend([bottom, next_bottom, next_top]);
        points.extend([bottom, next_top, top]);
    }
    let points: Vec<[f32; 3]> = points
        .into_iter()
        .map(|point| (point * scale).to_array())
        .collect();
    let indices = (0..).zip(&points).map(|(index, _)| index);
    let indices = Indices::U32(indices.collect());
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_computed_flat_normals()
    .with_inserted_indices(indices)
}

/// Returns the size of a rectangle for each cell of a layer, without gaps or overlaps. The rows of
/// a hex grid are closer to each other than the size of a cell.
// The targets of a 2D view are sprites, because Bevy only reacts to the mouse on a mesh if the app
// adds the `MeshPickingPlugin`.
fn sprite_size<C: CoordinateSystem>(layout: &GridLayout) -> Vec2 {
    let way = |dx, dy| {
        let delta = GridDelta::new(dx, dy, 0);
        Vec3::from(layout.offset::<C>(GridPosition::default(), delta)).abs()
    };
    // The next row is shifted on a hex grid, but not the one after it.
    let size = way(1, 0) + way(0, 2) / 2.0;
    size.truncate()
}
