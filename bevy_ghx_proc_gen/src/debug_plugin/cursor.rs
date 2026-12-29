//! The cursors that point at cells, and the information about these cells.

use std::fmt;
use std::time::Duration;

use bevy::app::{App, PostUpdate, PreUpdate, Startup, Update};
use bevy::camera::Camera;
use bevy::color::palettes::css::GREEN;
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::lifecycle::RemovedComponents;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::name::Name;
use bevy::ecs::observer::On;
use bevy::ecs::query::{Changed, Has, With, Without};
use bevy::ecs::resource::Resource;
#[cfg(feature = "log")]
use bevy::ecs::system::Local;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::input::keyboard::KeyCode;
use bevy::input::ButtonInput;
#[cfg(feature = "log")]
use bevy::log::warn;
#[cfg(feature = "picking")]
use bevy::picking::Pickable;
use bevy::text::{LineBreak, TextColor, TextFont, TextLayout, TextSpan};
use bevy::time::{Time, Timer, TimerMode};
use bevy::transform::components::GlobalTransform;
use bevy::transform::TransformSystems;
use bevy::ui::widget::{Text, TextUiWriter};
use bevy::ui::{BackgroundColor, Node, PositionType, UiRect, UiSystems, Val};
use bevy::utils::default;
use bevy_ghx_grid::debug_plugin::markers::{self, GridMarker, MarkerDespawnEvent};
use ghx_proc_gen::generator::{Generator, ModelVariations};
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::grid::GridIndex;
use ghx_proc_gen::ghx_grid::position::{GridDelta, GridPosition};
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

use crate::events::{CellsGeneratedEvent, GenerationResetEvent};
use crate::named_observer::add_named_observer;

use super::generation::{dequeue_generation_updates, ActiveGeneration};
use super::plugin::{CursorUiMode, GridCursorsUiSettings, ProcGenKeyBindings};

/// Adds what the cursors on the grids of every coordinate system share.
pub(super) fn add_shared_systems(app: &mut App, ui_mode: CursorUiMode) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.init_resource::<SelectionCursorMarkerSettings>()
        .init_resource::<CursorKeyboardMovement>()
        .init_resource::<CursorKeyboardMovementSettings>()
        .init_resource::<PendingCursorMove>()
        .add_systems(
            Startup,
            setup_cursor::<SelectCursor>.after(setup_cursors_overlays),
        )
        // Bevy also handles picking in `PreUpdate`.
        .add_systems(
            PreUpdate,
            (
                forget_removed_generations,
                deselect_from_keybinds,
                switch_generation_selection_from_keybinds,
                read_cursor_move_from_keybinds,
            )
                .chain(),
        );

    match ui_mode {
        CursorUiMode::None => (),
        CursorUiMode::Panel => {
            app.init_resource::<GridCursorsUiSettings>()
                .add_systems(Startup, setup_cursors_panel)
                .add_systems(
                    PostUpdate,
                    update_selection_cursor_panel_text.before(UiSystems::Content),
                );
        }
        CursorUiMode::Overlay => {
            app.init_resource::<GridCursorsUiSettings>()
                .add_systems(Startup, setup_cursors_overlays)
                .add_systems(
                    PostUpdate,
                    update_cursors_overlays
                        .after(TransformSystems::Propagate)
                        .before(UiSystems::Content),
                );
        }
    }
}

/// Adds the systems of the cursors on the grids of one coordinate system.
pub(super) fn add_systems<C: CoordinateSystem>(app: &mut App) {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.add_systems(
        PreUpdate,
        (
            mark_generations::<C>.before(forget_removed_generations),
            move_selection::<C>.after(read_cursor_move_from_keybinds),
        ),
    )
    .add_systems(
        Update,
        // A generation that starts again clears the cursor under the mouse.
        update_cursors_info_on_cursors_changes::<C>.after(dequeue_generation_updates::<C>),
    );
    add_named_observer!(update_cursors_info_on_generation_reset::<C>, app);
    add_named_observer!(update_cursors_info_on_generated_cells::<C>, app);
}

/// Marks an entity with a grid and its generator, of any coordinate system.
#[derive(Component, Clone, Copy, Debug)]
pub struct DebugGeneration;

/// Adds [`DebugGeneration`] to each new generator with a grid, and removes it from an entity that
/// loses one of them.
pub fn mark_generations<C: CoordinateSystem>(
    mut commands: Commands,
    mut removed_generators: RemovedComponents<Generator<C, RegularGrid<C>>>,
    mut removed_grids: RemovedComponents<RegularGrid<C>>,
    generations: Query<
        (Entity, Has<DebugGeneration>),
        (With<Generator<C, RegularGrid<C>>>, With<RegularGrid<C>>),
    >,
) {
    let changed_entities = removed_generators.read().chain(removed_grids.read());
    for entity in changed_entities {
        // The component can be back already.
        if generations.contains(entity) {
            continue;
        }
        if let Ok(mut entity) = commands.get_entity(entity) {
            entity.remove::<DebugGeneration>();
        }
    }
    for (entity, is_marked) in &generations {
        if !is_marked {
            commands.entity(entity).insert(DebugGeneration);
        }
    }
}

/// Clears the [`ActiveGeneration`] and the cursors whose entity was despawned, or lost its
/// generator or its grid.
pub fn forget_removed_generations(
    generations: Query<(), With<DebugGeneration>>,
    mut active_generation: ResMut<ActiveGeneration>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    mut cursors: Query<&mut Cursor>,
) {
    let is_removed = |entity: Entity| !generations.contains(entity);
    if active_generation.0.is_some_and(is_removed) {
        active_generation.0 = None;
    }
    for mut cursor in &mut cursors {
        if cursor.0.is_some_and(|cell| is_removed(cell.grid)) {
            clear_cursor(&mut cursor, &mut marker_events);
        }
    }
}

/// Marks the camera that shows the information next to the cursors, if there are several cameras.
#[derive(Component, Clone, Copy, Debug)]
pub struct GridCursorsOverlayCamera;

/// Marks the root of the panel that shows the information about the cells under the cursors.
#[derive(Component, Clone, Copy, Debug)]
pub struct CursorsPanelRoot;

/// Marks the parent of the information that is next to each cursor.
#[derive(Component, Clone, Copy, Debug)]
pub struct CursorsOverlaysRoot;

/// Marks the text of the panel.
#[derive(Component, Clone, Copy, Debug)]
pub struct CursorsPanelText;

/// The cell that a [`Cursor`] points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TargetedCell {
    /// The entity of the grid.
    pub grid: Entity,
    /// The index of the cell in the grid.
    pub index: GridIndex,
    /// The position of the cell in the grid.
    pub position: GridPosition,
    /// The entity of the [`GridMarker`] that shows the cursor.
    pub marker: Entity,
}

impl fmt::Display for TargetedCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, index: {}", self.position, self.index)
    }
}

/// A cursor, with the cell that it points at.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor(pub Option<TargetedCell>);

/// What a generator knows about the cell that a [`Cursor`] points at.
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct CursorInfo {
    /// The number of models that still fit on the cell. Each rotation of a model counts.
    pub total_models_count: usize,
    /// The models that still fit on the cell, with their rotations.
    pub models_variations: Vec<ModelVariations>,
}

impl CursorInfo {
    /// Removes all the information.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn update<C: CoordinateSystem>(
        &mut self,
        generator: &Generator<C, RegularGrid<C>>,
        cell_index: GridIndex,
    ) {
        self.models_variations = generator.model_variations_on(cell_index);
        let counts = self.models_variations.iter();
        self.total_models_count = counts.map(|model| model.rotations.len()).sum::<usize>();
    }
}

/// The component that marks a kind of cursor.
pub trait CursorBehavior: Component + Default {
    /// Returns whether the grid under this cursor becomes the [`ActiveGeneration`].
    #[must_use]
    fn updates_active_generation() -> bool;
}

/// The information next to a cursor.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CursorOverlay {
    /// The entity of the cursor.
    pub cursor_entity: Entity,
}

/// The settings of a kind of cursor.
pub trait CursorMarkerSettings: Resource {
    /// Returns the color of the marker of this cursor.
    #[must_use]
    fn color(&self) -> Color;
}

/// The color of the marker on the selected cell.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SelectionCursorMarkerSettings(pub Color);

impl Default for SelectionCursorMarkerSettings {
    fn default() -> Self {
        Self(Color::Srgba(GREEN))
    }
}

impl CursorMarkerSettings for SelectionCursorMarkerSettings {
    fn color(&self) -> Color {
        self.0
    }
}

/// Marks the cursor on the selected cell.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SelectCursor;

impl CursorBehavior for SelectCursor {
    fn updates_active_generation() -> bool {
        true
    }
}

// The section 0 is the text of the panel itself, which is empty.
/// The section of the panel text for the cell under the mouse.
pub const OVER_CURSOR_SECTION_INDEX: usize = 1;
/// The section of the panel text for the selected cell.
pub const SELECTION_CURSOR_SECTION_INDEX: usize = 2;

/// The axis on which the keyboard moves the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CursorAxis {
    /// The X coordinate of the cells.
    X,
    /// The Y coordinate of the cells.
    Y,
    /// The Z coordinate of the cells.
    Z,
}

impl CursorAxis {
    /// Returns the axis whose key is pressed.
    #[must_use]
    pub fn pressed(keys: &ButtonInput<KeyCode>, key_bindings: &ProcGenKeyBindings) -> Option<Self> {
        let keys_of_axes = [
            (key_bindings.cursor_x_axis, Self::X),
            (key_bindings.cursor_y_axis, Self::Y),
            (key_bindings.cursor_z_axis, Self::Z),
        ];
        let mut keys_of_axes = keys_of_axes.into_iter();
        let (_, axis) = keys_of_axes.find(|(key, _)| keys.pressed(*key))?;
        Some(axis)
    }

    fn delta(self, cells: i32) -> GridDelta {
        match self {
            Self::X => GridDelta::new(cells, 0, 0),
            Self::Y => GridDelta::new(0, cells, 0),
            Self::Z => GridDelta::new(0, 0, cells),
        }
    }
}

/// Spawns the panel of the cursors.
pub fn setup_cursors_panel(mut commands: Commands, ui_config: Res<GridCursorsUiSettings>) {
    let root = commands
        .spawn((
            CursorsPanelRoot,
            Name::new("CursorsPanelRoot"),
            BackgroundColor(ui_config.background_color),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Percent(1.),
                bottom: Val::Percent(1.),
                top: Val::Auto,
                left: Val::Auto,
                padding: UiRect::all(Val::Px(4.0)),
                ..default()
            },
        ))
        .id();
    let text = commands
        .spawn((
            CursorsPanelText,
            TextFont::from_font_size(ui_config.font_size),
            TextColor(ui_config.text_color),
            Text::default(),
        ))
        // The cell under the mouse
        .with_child((
            TextSpan::default(),
            TextFont::from_font_size(ui_config.font_size),
            TextColor(ui_config.text_color),
        ))
        // The selected cell
        .with_child((
            TextSpan::default(),
            TextFont::from_font_size(ui_config.font_size),
            TextColor(ui_config.text_color),
        ))
        .id();

    commands.entity(root).add_child(text);
}

/// Spawns the parent of the information that is next to the cursors.
pub fn setup_cursors_overlays(mut commands: Commands) {
    commands.spawn((
        CursorsOverlaysRoot,
        Name::new("CursorsOverlaysRoot"),
        Node::default(),
        #[cfg(feature = "picking")]
        Pickable::IGNORE,
    ));
}

/// Spawns a cursor, and the information next to it.
pub fn setup_cursor<B: CursorBehavior>(
    mut commands: Commands,
    overlays_root: Query<Entity, With<CursorsOverlaysRoot>>,
) {
    let cursor_entity = commands
        .spawn((Cursor::default(), CursorInfo::default(), B::default()))
        .id();

    let Ok(root) = overlays_root.single() else {
        // No overlays
        return;
    };

    let cursor_overlay_entity = commands.spawn(CursorOverlay { cursor_entity }).id();
    commands.entity(root).add_child(cursor_overlay_entity);

    #[cfg(feature = "picking")]
    commands
        .entity(cursor_overlay_entity)
        .insert(Pickable::IGNORE);
}

/// Updates the [`CursorInfo`] of each cursor that points at another cell.
///
/// If you add this system yourself, run it after [`dequeue_generation_updates`] and after the
/// systems that move the cursors.
pub fn update_cursors_info_on_cursors_changes<C: CoordinateSystem>(
    mut moved_cursors: Query<(&mut CursorInfo, &Cursor), Changed<Cursor>>,
    generators: Query<&Generator<C, RegularGrid<C>>>,
) {
    for (mut cursor_info, cursor) in &mut moved_cursors {
        let Some(cell) = &cursor.0 else {
            cursor_info.clear();
            continue;
        };
        if let Ok(generator) = generators.get(cell.grid) {
            cursor_info.update(generator, cell.index);
        }
    }
}

/// Updates the [`CursorInfo`] of the cursors on a grid that starts again.
pub fn update_cursors_info_on_generation_reset<C: CoordinateSystem>(
    reset: On<GenerationResetEvent>,
    generators: Query<&Generator<C, RegularGrid<C>>>,
    cursors: Query<(&Cursor, &mut CursorInfo)>,
) {
    update_cursors_info_on_grid(reset.event().0, &generators, cursors);
}

/// Updates the [`CursorInfo`] of the cursors on a grid with new generated cells.
pub fn update_cursors_info_on_generated_cells<C: CoordinateSystem>(
    cells_generated: On<CellsGeneratedEvent>,
    generators: Query<&Generator<C, RegularGrid<C>>>,
    cursors: Query<(&Cursor, &mut CursorInfo)>,
) {
    update_cursors_info_on_grid(cells_generated.event().entity, &generators, cursors);
}

/// A new model can change which models fit on every other cell, so all the cursors on the grid need
/// an update.
fn update_cursors_info_on_grid<C: CoordinateSystem>(
    grid: Entity,
    generators: &Query<&Generator<C, RegularGrid<C>>>,
    mut cursors: Query<(&Cursor, &mut CursorInfo)>,
) {
    let Ok(generator) = generators.get(grid) else {
        return;
    };
    for (cursor, mut cursor_info) in &mut cursors {
        if let Some(cell) = cursor.0.filter(|cell| cell.grid == grid) {
            cursor_info.update(generator, cell.index);
        }
    }
}

/// Shows the information about the selected cell in the panel.
///
/// If you add this system yourself, run it in [`PostUpdate`] before [`UiSystems::Content`], so that
/// the text appears in the same frame.
pub fn update_selection_cursor_panel_text(
    writer: TextUiWriter,
    cursors_panel_text: Query<Entity, With<CursorsPanelText>>,
    updated_cursors: Query<(&CursorInfo, &Cursor), (Changed<CursorInfo>, With<SelectCursor>)>,
) {
    if let Ok((cursor_info, cursor)) = updated_cursors.single() {
        let cell = cursor.0.as_ref();
        let text = cell.map(|cell| {
            let info = cursor_info_to_string(cell, cursor_info);
            format!("Selected:\n{info}")
        });
        let section = SELECTION_CURSOR_SECTION_INDEX;
        set_panel_text(
            writer,
            cursors_panel_text,
            section,
            text.unwrap_or_default(),
        );
    }
}

pub(super) fn set_panel_text(
    mut writer: TextUiWriter,
    cursors_panel_text: Query<Entity, With<CursorsPanelText>>,
    section_index: usize,
    text: String,
) {
    for panel in &cursors_panel_text {
        if let Some(mut section) = writer.get_text(panel, section_index) {
            section.clone_from(&text);
        }
    }
}

/// Removes the selection when the user presses [`ProcGenKeyBindings::deselect`].
pub fn deselect_from_keybinds(
    keys: Res<ButtonInput<KeyCode>>,
    key_bindings: Res<ProcGenKeyBindings>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    mut selection_cursor: Query<&mut Cursor, With<SelectCursor>>,
) {
    if !keys.just_pressed(key_bindings.deselect) {
        return;
    }
    if let Ok(mut cursor) = selection_cursor.single_mut() {
        // Taking the cell marks the cursor as changed.
        if cursor.0.is_some() {
            clear_cursor(&mut cursor, &mut marker_events);
        }
    }
}

/// Removes the cell of a cursor, and its marker.
pub(super) fn clear_cursor(
    cursor: &mut Cursor,
    marker_events: &mut MessageWriter<MarkerDespawnEvent>,
) {
    if let Some(cell) = cursor.0.take() {
        marker_events.write(MarkerDespawnEvent::Marker(cell.marker));
    }
}

/// Moves the selection to the next grid when the user presses [`ProcGenKeyBindings::switch_grid`].
/// The grid becomes the [`ActiveGeneration`].
pub fn switch_generation_selection_from_keybinds(
    mut commands: Commands,
    mut active_generation: ResMut<ActiveGeneration>,
    keys: Res<ButtonInput<KeyCode>>,
    marker_settings: Res<SelectionCursorMarkerSettings>,
    key_bindings: Res<ProcGenKeyBindings>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    mut selection_cursor: Query<&mut Cursor, With<SelectCursor>>,
    generations: Query<Entity, With<DebugGeneration>>,
) {
    if !keys.just_pressed(key_bindings.switch_grid) {
        return;
    }
    let Ok(mut cursor) = selection_cursor.single_mut() else {
        return;
    };
    // The order of a query changes when a grid gets its first marker.
    let first = generations.iter().min();
    let next = generations.iter();
    let next = next
        .filter(|&entity| Some(entity) > active_generation.0)
        .min();
    let Some(entity) = next.or(first) else {
        return;
    };
    active_generation.0 = Some(entity);
    clear_cursor(&mut cursor, &mut marker_events);
    cursor.0 = Some(select_first_cell(
        &mut commands,
        entity,
        marker_settings.color(),
    ));
}

/// Spawns the marker of a cursor on the first cell of a grid. A grid with a generator has at least
/// one cell.
fn select_first_cell(commands: &mut Commands, grid: Entity, color: Color) -> TargetedCell {
    let position = GridPosition::default();
    TargetedCell {
        grid,
        index: 0,
        position,
        marker: markers::spawn_marker(commands, grid, color, position),
    }
}

const DEFAULT_COOLDOWN: Duration = Duration::from_millis(140);
const SHORT_COOLDOWN: Duration = Duration::from_millis(45);
const SPEED_UP_DELAY: Duration = Duration::from_millis(350);

/// How fast the selection moves while a key is pressed.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct CursorKeyboardMovementSettings {
    /// The time between two moves at first.
    pub default_cooldown: Duration,
    /// The time between two moves once the selection moves faster.
    pub short_cooldown: Duration,
    /// How long a key must be pressed before the selection moves faster.
    pub speed_up_delay: Duration,
}

impl Default for CursorKeyboardMovementSettings {
    fn default() -> Self {
        Self {
            default_cooldown: DEFAULT_COOLDOWN,
            short_cooldown: SHORT_COOLDOWN,
            speed_up_delay: SPEED_UP_DELAY,
        }
    }
}

/// The timers of a key that moves the selection.
#[derive(Resource, Clone, Debug)]
#[non_exhaustive]
pub struct CursorKeyboardMovement {
    /// The time until the next move.
    pub cooldown: Timer,
    /// The time until the selection moves faster.
    pub speed_up_timer: Timer,
}

impl Default for CursorKeyboardMovement {
    fn default() -> Self {
        Self {
            cooldown: Timer::new(DEFAULT_COOLDOWN, TimerMode::Once),
            speed_up_timer: Timer::new(SPEED_UP_DELAY, TimerMode::Once),
        }
    }
}

/// How the keyboard moves the selection in this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorMove {
    /// The axis whose key is pressed.
    pub axis: CursorAxis,
    /// By how many cells the selection moves. It can be negative.
    pub cells: i32,
}

/// The [`CursorMove`] of this frame, if there is one.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PendingCursorMove(pub Option<CursorMove>);

/// Updates the [`PendingCursorMove`] when the user presses the key of an axis with
/// [`ProcGenKeyBindings::prev_cell`] or [`ProcGenKeyBindings::next_cell`].
///
/// If no cell is selected, it selects the first cell of the [`ActiveGeneration`] instead.
pub fn read_cursor_move_from_keybinds(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    key_bindings: Res<ProcGenKeyBindings>,
    marker_settings: Res<SelectionCursorMarkerSettings>,
    movement_settings: Res<CursorKeyboardMovementSettings>,
    mut movement: ResMut<CursorKeyboardMovement>,
    mut pending_move: ResMut<PendingCursorMove>,
    mut active_generation: ResMut<ActiveGeneration>,
    mut selection_cursor: Query<&mut Cursor, With<SelectCursor>>,
    generations: Query<Entity, With<DebugGeneration>>,
) {
    pending_move.0 = None;
    let Ok(mut cursor) = selection_cursor.single_mut() else {
        return;
    };
    let Some(axis) = CursorAxis::pressed(&keys, &key_bindings) else {
        return;
    };
    let Some(cells) = movement.cells_to_move(&keys, &key_bindings, &time, &movement_settings)
    else {
        return;
    };

    if cursor.0.is_some() {
        pending_move.0 = Some(CursorMove { axis, cells });
        return;
    }
    let generation = active_generation.0.or_else(|| generations.iter().min());
    if let Some(entity) = generation {
        active_generation.0 = Some(entity);
        cursor.0 = Some(select_first_cell(
            &mut commands,
            entity,
            marker_settings.color(),
        ));
    }
}

/// Moves the selection by the [`PendingCursorMove`], if the cell is in the grid.
pub fn move_selection<C: CoordinateSystem>(
    mut commands: Commands,
    pending_move: Res<PendingCursorMove>,
    marker_settings: Res<SelectionCursorMarkerSettings>,
    mut marker_events: MessageWriter<MarkerDespawnEvent>,
    mut selection_cursor: Query<&mut Cursor, With<SelectCursor>>,
    grids: Query<&RegularGrid<C>>,
) {
    let (Some(CursorMove { axis, cells }), Ok(mut cursor)) =
        (pending_move.0, selection_cursor.single_mut())
    else {
        return;
    };
    let Some(cell) = cursor.0 else {
        return;
    };
    let Ok(grid) = grids.get(cell.grid) else {
        // It can have another coordinate system.
        return;
    };
    let position = grid.offset(cell.position, axis.delta(cells));
    if let Some(index) = position.and_then(|position| grid.index_from_pos(position)) {
        clear_cursor(&mut cursor, &mut marker_events);
        let color = marker_settings.color();
        cursor.0 = spawn_marker_and_create_cursor(&mut commands, cell.grid, grid, index, color);
    }
}

impl CursorKeyboardMovement {
    /// Returns by how many cells the selection moves in this frame. It moves as soon as a key is
    /// pressed. If the key stays pressed, the selection moves again after each cooldown, which is
    /// shorter after a while.
    fn cells_to_move(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        key_bindings: &ProcGenKeyBindings,
        time: &Time,
        settings: &CursorKeyboardMovementSettings,
    ) -> Option<i32> {
        let (previous, next) = (key_bindings.prev_cell, key_bindings.next_cell);
        let is_new_press = keys.any_just_pressed([previous, next]);
        if is_new_press || !keys.any_pressed([previous, next]) {
            self.cooldown = Timer::new(settings.default_cooldown, TimerMode::Once);
            self.speed_up_timer = Timer::new(settings.speed_up_delay, TimerMode::Once);
        } else {
            self.cooldown.tick(time.delta());
            if self.speed_up_timer.tick(time.delta()).just_finished() {
                self.cooldown.set_duration(settings.short_cooldown);
            }
        }

        let is_move = is_new_press || self.cooldown.is_finished();
        let cells = if keys.pressed(previous) {
            -1
        } else if keys.pressed(next) {
            1
        } else {
            return None;
        };
        is_move.then(|| {
            self.cooldown.reset();
            cells
        })
    }
}

/// Spawns the [`GridMarker`] of a cursor, and returns the cell that the cursor points at, or `None`
/// if this cell is outside the grid.
#[must_use]
pub fn spawn_marker_and_create_cursor<C: CoordinateSystem>(
    commands: &mut Commands,
    grid_entity: Entity,
    grid: &RegularGrid<C>,
    cell_index: GridIndex,
    color: Color,
) -> Option<TargetedCell> {
    let position = grid.pos_from_index(cell_index)?;
    Some(TargetedCell {
        grid: grid_entity,
        index: cell_index,
        position,
        marker: markers::spawn_marker(commands, grid_entity, color, position),
    })
}

/// Returns the text that describes a cell, with the first models that still fit on it.
#[must_use]
pub fn cursor_info_to_string(cursor: &TargetedCell, cursor_info: &CursorInfo) -> String {
    let models = match cursor_info.models_variations.as_slice() {
        [] => "No models possible\n".to_owned(),
        [model] => format!("Model: {{{model}}}\n"),
        [first, second, others @ ..] => {
            let end = if others.is_empty() { "" } else { "...\n" };
            format!(
                "{} possible models, {} variations:\n{{{first}}}\n{{{second}}}\n{end}",
                cursor_info.models_variations.len(),
                cursor_info.total_models_count,
            )
        }
    };
    format!("Grid: {{{cursor}}}\n{models}")
}

/// Shows the information next to each cursor.
///
/// If you add this system yourself, run it in [`PostUpdate`], after [`TransformSystems::Propagate`]
/// and before [`UiSystems::Content`]. Before the first one, the marker of a new cursor has no
/// position yet. After the second one, the text only appears in the next frame.
pub fn update_cursors_overlays(
    #[cfg(feature = "log")] mut has_warned: Local<bool>,
    mut commands: Commands,
    ui_config: Res<GridCursorsUiSettings>,
    just_one_camera: Query<(&Camera, &GlobalTransform), Without<GridCursorsOverlayCamera>>,
    overlay_camera: Query<(&Camera, &GlobalTransform), With<GridCursorsOverlayCamera>>,
    cursor_overlays: Query<(Entity, &CursorOverlay)>,
    cursors: Query<(&CursorInfo, &Cursor)>,
    markers: Query<&GlobalTransform, With<GridMarker>>,
) {
    let camera = overlay_camera
        .single()
        .or_else(|_| just_one_camera.single());
    let Ok((camera, camera_transform)) = camera else {
        #[cfg(feature = "log")]
        if !*has_warned {
            warn!("The information next to the cursors needs exactly one camera, or one with the component `GridCursorsOverlayCamera`. You can also change the `CursorUiMode`.");
            *has_warned = true;
        }
        for (overlay_entity, _) in &cursor_overlays {
            commands.entity(overlay_entity).insert(Text::default());
        }
        return;
    };

    for (overlay_entity, overlay) in &cursor_overlays {
        let Ok((cursor_info, cursor)) = cursors.get(overlay.cursor_entity) else {
            continue;
        };
        let marker = cursor
            .0
            .as_ref()
            .and_then(|cell| Some((cell, markers.get(cell.marker).ok()?)));
        let Some((cell, marker_transform)) = marker else {
            commands.entity(overlay_entity).insert(Text::default());
            continue;
        };
        let marker_position = marker_transform.translation();
        let Ok(on_screen) = camera.world_to_viewport(camera_transform, marker_position) else {
            // The cell is behind the camera, for example.
            commands.entity(overlay_entity).insert(Text::default());
            continue;
        };
        commands.entity(overlay_entity).insert((
            BackgroundColor(ui_config.background_color),
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextColor(ui_config.text_color),
            TextFont::from_font_size(ui_config.font_size),
            Text(cursor_info_to_string(cell, cursor_info)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(on_screen.x + 5.0),
                top: Val::Px(on_screen.y + 5.0),
                ..default()
            },
        ));
    }
}
