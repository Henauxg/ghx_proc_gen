//! Runs the generators of the debug plugin, at once or step by step.

use std::time::Duration;

use bevy::app::{App, Update};
use bevy::color::palettes::css::RED;
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::{With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::input::keyboard::KeyCode;
use bevy::input::ButtonInput;
#[cfg(feature = "log")]
use bevy::log::{info, warn};
use bevy::platform::collections::HashSet;
use bevy::prelude::{Deref, DerefMut};
use bevy::time::{Time, Timer, TimerMode};
use bevy_ghx_grid::debug_plugin::markers;
use ghx_proc_gen::generator::observer::{GenerationUpdate, QueuedObserver};
use ghx_proc_gen::generator::{GenerationStatus, Generator};
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use ghx_proc_gen::GeneratorError;

use crate::events::{CellsGeneratedEvent, GenerationResetEvent};
use crate::grid_cell::VoidCells;

use super::plugin::{shortcuts_are_paused, ProcGenKeyBindings};

/// Adds what the generators of every coordinate system share.
pub(super) fn add_shared_systems(app: &mut App, view_mode: GenerationViewMode) {
    use bevy::ecs::schedule::common_conditions::{not, resource_changed};
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.insert_resource(view_mode)
        .init_resource::<ActiveGeneration>()
        .init_resource::<GenerationControl>()
        .init_resource::<StepByStepTimed>()
        .add_message::<GenerationRequest>()
        .add_systems(
            Update,
            (
                (update_generation_control, request_step_from_keybinds)
                    .run_if(not(shortcuts_are_paused)),
                (
                    update_step_timer.run_if(resource_changed::<GenerationViewMode>),
                    tick_step_timer.run_if(is_timed),
                )
                    .chain(),
            ),
        );
}

/// Adds the systems that run the generators of one coordinate system.
pub(super) fn add_systems<C: CoordinateSystem>(app: &mut App) {
    use bevy::ecs::schedule::common_conditions::not;
    use bevy::ecs::schedule::IntoScheduleConfigs;

    app.add_systems(
        Update,
        (
            update_active_generation::<C>,
            insert_error_markers_to_new_generations::<C>,
            handle_generation_requests::<C>.after(request_step_from_keybinds),
            step_by_step_timed_update::<C>
                .after(tick_step_timer)
                .run_if(is_timed),
            step_by_step_input_update::<C>
                .run_if(is_manual)
                .run_if(not(shortcuts_are_paused)),
            generate_all::<C>.run_if(is_final),
            dequeue_generation_updates::<C>,
        )
            .chain(),
    );
}

fn is_timed(view_mode: Res<GenerationViewMode>) -> bool {
    matches!(*view_mode, GenerationViewMode::StepByStepTimed { .. })
}

fn is_manual(view_mode: Res<GenerationViewMode>) -> bool {
    *view_mode == GenerationViewMode::StepByStepManual
}

fn is_final(view_mode: Res<GenerationViewMode>) -> bool {
    *view_mode == GenerationViewMode::Final
}

/// When the debug plugin generates the cells. It can change while the app runs.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationViewMode {
    /// Generates some steps, then waits.
    StepByStepTimed {
        /// The number of steps between two waits.
        steps_count: u32,
        /// The time to wait.
        interval: Duration,
    },
    /// Generates a step each time that the user presses a key.
    StepByStepManual,
    /// Generates the whole grid at once.
    #[default]
    Final,
}

/// Asks the debug plugin to do something with the [`ActiveGeneration`], if it has a
/// [`QueuedObserver`]. It works in every [`GenerationViewMode`], and while the generation is
/// paused.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationRequest {
    /// Generates one step, unless the generation is done. After a failure, the generation starts
    /// again.
    Step,
    /// Starts again, and only keeps the initial cells and the painted ones.
    Restart,
}

/// Whether the debug plugin runs the active generator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationControlStatus {
    /// The generation waits until the user continues it.
    Paused,
    /// The generation runs.
    Ongoing,
}

impl GenerationControlStatus {
    /// Pauses the generation if it runs, and continues it otherwise.
    pub fn toggle(&mut self) {
        *self = match self {
            Self::Ongoing => Self::Paused,
            Self::Paused => Self::Ongoing,
        };
    }
}

/// Controls the generation, and when it pauses.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct GenerationControl {
    /// Whether the generation runs. It is paused at first.
    pub status: GenerationControlStatus,
    /// The entities of the generators that start again before their next step.
    pub need_reinit: HashSet<Entity>,
    /// Whether a step continues until it generates a cell with a model that has assets.
    pub skip_void_cells: bool,
    /// Whether the generation pauses when it is done.
    pub pause_when_done: bool,
    /// Whether the generation pauses when it fails. With [`GenerationViewMode::Final`], this is
    /// after the last retry.
    pub pause_on_error: bool,
    /// Whether the generation pauses when it starts again. With [`GenerationViewMode::Final`], the
    /// retries do not pause it.
    pub pause_on_reinitialize: bool,
}

impl Default for GenerationControl {
    fn default() -> Self {
        Self {
            status: GenerationControlStatus::Paused,
            need_reinit: HashSet::default(),
            skip_void_cells: true,
            pause_when_done: true,
            pause_on_error: true,
            pause_on_reinitialize: true,
        }
    }
}

/// The timer of [`GenerationViewMode::StepByStepTimed`]. It keeps its values while the mode is
/// another one.
#[derive(Resource, Clone, Debug)]
#[non_exhaustive]
pub struct StepByStepTimed {
    /// The number of steps to generate each time that the timer ends.
    pub steps_count: u32,
    /// The time between two groups of steps.
    pub timer: Timer,
}

impl StepByStepTimed {
    /// Creates a timer that ends after each `interval`.
    #[must_use]
    pub fn new(steps_count: u32, interval: Duration) -> Self {
        Self {
            steps_count,
            timer: Timer::new(interval, TimerMode::Repeating),
        }
    }
}

impl Default for StepByStepTimed {
    fn default() -> Self {
        Self::new(1, DEFAULT_STEP_INTERVAL)
    }
}

const DEFAULT_STEP_INTERVAL: Duration = Duration::from_millis(20);

/// The markers of the cells on which a generation failed.
#[derive(Component, Clone, Debug, Default, Deref, DerefMut, PartialEq, Eq)]
pub struct ErrorMarkers(pub Vec<Entity>);

/// Returns whether the generation failed. The last cell can fail too, so the number of cells that
/// are left does not tell it.
pub(super) fn is_failed(error_markers: Option<&ErrorMarkers>) -> bool {
    error_markers.is_some_and(|markers| !markers.is_empty())
}

/// The entity of the generator that the debug plugin runs, or `None` if there is no generator yet.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveGeneration(pub Option<Entity>);

/// Adds [`ErrorMarkers`] to each new generator.
pub fn insert_error_markers_to_new_generations<C: CoordinateSystem>(
    mut commands: Commands,
    new_generations: Query<Entity, (With<Generator<C>>, Without<ErrorMarkers>)>,
) {
    for entity in &new_generations {
        commands.entity(entity).insert(ErrorMarkers::default());
    }
}

/// Chooses the active generation if there is none.
pub fn update_active_generation<C: CoordinateSystem>(
    mut active_generation: ResMut<ActiveGeneration>,
    generations: Query<Entity, (With<Generator<C>>, With<RegularGrid<C>>)>,
) {
    if active_generation.0.is_some() {
        return;
    }
    if let Some(entity) = generations.iter().last() {
        active_generation.0 = Some(entity);
    }
}

/// Pauses or continues the generation when the user presses [`ProcGenKeyBindings::pause_toggle`].
pub fn update_generation_control(
    keys: Res<ButtonInput<KeyCode>>,
    key_bindings: Res<ProcGenKeyBindings>,
    mut generation_control: ResMut<GenerationControl>,
) {
    if keys.just_pressed(key_bindings.pause_toggle) {
        generation_control.status.toggle();
    }
}

/// Starts the generator again if it has to, and returns whether the generation can go on.
fn reinitialize_if_needed<C: CoordinateSystem>(
    generation_control: &mut GenerationControl,
    generator: &mut Generator<C>,
    entity: Entity,
) -> bool {
    if !generation_control.need_reinit.remove(&entity) {
        return true;
    }
    if generator.reinitialize() == GenerationStatus::Done {
        handle_generation_done(generation_control, generator, entity, 1);
        return false;
    }
    if generation_control.pause_on_reinitialize {
        generation_control.status = GenerationControlStatus::Paused;
        return false;
    }
    true
}

#[cfg_attr(
    not(feature = "log"),
    expect(unused_variables, reason = "only the log uses them")
)]
pub(super) fn handle_generation_done<C: CoordinateSystem>(
    generation_control: &mut GenerationControl,
    generator: &Generator<C>,
    entity: Entity,
    try_count: u32,
) {
    #[cfg(feature = "log")]
    info!(
        "Generation of {entity} done after {try_count} tries, with the seed {}, on the grid: {}",
        generator.seed(),
        generator.grid()
    );
    generation_control.need_reinit.insert(entity);
    if generation_control.pause_when_done {
        generation_control.status = GenerationControlStatus::Paused;
    }
}

#[cfg_attr(
    not(feature = "log"),
    expect(unused_variables, reason = "only the log uses them")
)]
pub(super) fn handle_generation_error<C: CoordinateSystem>(
    generation_control: &mut GenerationControl,
    generator: &Generator<C>,
    entity: Entity,
    error: GeneratorError,
) {
    #[cfg(feature = "log")]
    warn!(
        "Generation of {entity} failed: {error}, with the seed {}, on the grid: {}",
        generator.seed(),
        generator.grid()
    );
    generation_control.need_reinit.insert(entity);
    if generation_control.pause_on_error {
        generation_control.status = GenerationControlStatus::Paused;
    }
}

/// Requests a step when the user presses [`ProcGenKeyBindings::step`] while the generation is
/// paused.
pub fn request_step_from_keybinds(
    keys: Res<ButtonInput<KeyCode>>,
    key_bindings: Res<ProcGenKeyBindings>,
    generation_control: Res<GenerationControl>,
    mut requests: MessageWriter<GenerationRequest>,
) {
    let is_paused = generation_control.status == GenerationControlStatus::Paused;
    if is_paused && keys.just_pressed(key_bindings.step) {
        requests.write(GenerationRequest::Step);
    }
}

/// Handles each [`GenerationRequest`].
pub fn handle_generation_requests<C: CoordinateSystem>(
    mut requests: MessageReader<GenerationRequest>,
    mut generation_control: ResMut<GenerationControl>,
    active_generation: Res<ActiveGeneration>,
    mut observed_generators: Query<
        (&mut Generator<C>, Option<&VoidCells>, Option<&ErrorMarkers>),
        With<QueuedObserver>,
    >,
) {
    for request in requests.read() {
        let Some(entity) = active_generation.0 else {
            continue;
        };
        let Ok((mut generator, void_cells, error_markers)) = observed_generators.get_mut(entity)
        else {
            continue;
        };
        let is_done = generator.cells_left() == 0 && !is_failed(error_markers);
        match request {
            GenerationRequest::Step if is_done => (),
            GenerationRequest::Step => {
                step_generation(&mut generator, entity, void_cells, &mut generation_control);
            }
            GenerationRequest::Restart => {
                generation_control.need_reinit.insert(entity);
                reinitialize_if_needed(&mut generation_control, &mut generator, entity);
            }
        }
    }
}

/// Generates the whole grid of the [`ActiveGeneration`], if it has a [`QueuedObserver`] and is not
/// paused.
pub fn generate_all<C: CoordinateSystem>(
    mut generation_control: ResMut<GenerationControl>,
    active_generation: Res<ActiveGeneration>,
    mut observed_generators: Query<&mut Generator<C>, With<QueuedObserver>>,
) {
    if generation_control.status != GenerationControlStatus::Ongoing {
        return;
    }
    let Some(entity) = active_generation.0 else {
        return;
    };
    let Ok(mut generator) = observed_generators.get_mut(entity) else {
        return;
    };
    if !reinitialize_if_needed(&mut generation_control, &mut generator, entity) {
        return;
    }
    match generator.generate() {
        Ok(info) => {
            handle_generation_done(&mut generation_control, &generator, entity, info.try_count);
        }
        Err(error) => handle_generation_error(&mut generation_control, &generator, entity, error),
    }
}

/// Generates a step of the [`ActiveGeneration`] when the user presses [`ProcGenKeyBindings::step`]
/// or [`ProcGenKeyBindings::continuous_step`], if it has a [`QueuedObserver`] and is not paused.
pub fn step_by_step_input_update<C: CoordinateSystem>(
    keys: Res<ButtonInput<KeyCode>>,
    key_bindings: Res<ProcGenKeyBindings>,
    mut generation_control: ResMut<GenerationControl>,
    active_generation: Res<ActiveGeneration>,
    mut observed_generators: Query<(&mut Generator<C>, Option<&VoidCells>), With<QueuedObserver>>,
) {
    let is_step_requested =
        keys.just_pressed(key_bindings.step) || keys.pressed(key_bindings.continuous_step);
    if !is_step_requested || generation_control.status != GenerationControlStatus::Ongoing {
        return;
    }
    let Some(entity) = active_generation.0 else {
        return;
    };
    if let Ok((mut generator, void_cells)) = observed_generators.get_mut(entity) {
        step_generation(&mut generator, entity, void_cells, &mut generation_control);
    }
}

/// Gives the values of a new [`GenerationViewMode::StepByStepTimed`] to [`StepByStepTimed`].
pub fn update_step_timer(
    view_mode: Res<GenerationViewMode>,
    mut steps_and_timer: ResMut<StepByStepTimed>,
) {
    if let GenerationViewMode::StepByStepTimed {
        steps_count,
        interval,
    } = *view_mode
    {
        *steps_and_timer = StepByStepTimed::new(steps_count, interval);
    }
}

/// Advances the timer of [`StepByStepTimed`] if there is an [`ActiveGeneration`].
pub fn tick_step_timer(
    mut steps_and_timer: ResMut<StepByStepTimed>,
    time: Res<Time>,
    active_generation: Res<ActiveGeneration>,
) {
    if active_generation.0.is_some() {
        steps_and_timer.timer.tick(time.delta());
    }
}

/// Generates some steps of the [`ActiveGeneration`] each time that the timer of [`StepByStepTimed`]
/// ends, if it has a [`QueuedObserver`] and is not paused.
pub fn step_by_step_timed_update<C: CoordinateSystem>(
    mut generation_control: ResMut<GenerationControl>,
    steps_and_timer: Res<StepByStepTimed>,
    active_generation: Res<ActiveGeneration>,
    mut observed_generators: Query<(&mut Generator<C>, Option<&VoidCells>), With<QueuedObserver>>,
) {
    let Some(entity) = active_generation.0 else {
        return;
    };
    if !steps_and_timer.timer.is_finished() {
        return;
    }
    let Ok((mut generator, void_cells)) = observed_generators.get_mut(entity) else {
        return;
    };
    for _ in 0..steps_and_timer.steps_count {
        if generation_control.status != GenerationControlStatus::Ongoing {
            return;
        }
        step_generation(&mut generator, entity, void_cells, &mut generation_control);
    }
}

/// Reads what each generator did from its [`QueuedObserver`]. Sends the events
/// [`GenerationResetEvent`] and [`CellsGeneratedEvent`], and updates the [`ErrorMarkers`].
pub fn dequeue_generation_updates<C: CoordinateSystem>(
    mut commands: Commands,
    mut generators: Query<(
        Entity,
        &RegularGrid<C>,
        &mut QueuedObserver,
        Option<&mut ErrorMarkers>,
    )>,
) {
    for (entity, grid, mut observer, mut error_markers) in &mut generators {
        let mut is_reinitialized = false;
        let mut cells = Vec::new();
        let mut failed_cells = Vec::new();
        for update in observer.dequeue_all() {
            match update {
                GenerationUpdate::Generated(cell) => cells.push(cell),
                GenerationUpdate::Reinitializing(_) => {
                    is_reinitialized = true;
                    cells.clear();
                    failed_cells.clear();
                }
                GenerationUpdate::Failed(cell_index) => failed_cells.push(cell_index),
            }
        }

        if is_reinitialized {
            commands.trigger(GenerationResetEvent(entity));
        }
        if let Some(error_markers) = error_markers.as_mut() {
            if is_reinitialized {
                for marker in error_markers.drain(..) {
                    commands.entity(marker).try_despawn();
                }
            }
            let positions = failed_cells
                .into_iter()
                .filter_map(|index| grid.pos_from_index(index));
            for position in positions {
                let color = Color::Srgba(RED);
                let marker = markers::spawn_marker(&mut commands, entity, color, position);
                error_markers.push(marker);
            }
        }
        if !cells.is_empty() {
            commands.trigger(CellsGeneratedEvent { entity, cells });
        }
    }
}

fn step_generation<C: CoordinateSystem>(
    generator: &mut Generator<C>,
    entity: Entity,
    void_cells: Option<&VoidCells>,
    generation_control: &mut GenerationControl,
) {
    while reinitialize_if_needed(generation_control, generator, entity) {
        let (status, cells) = match generator.select_and_propagate_collected() {
            Ok(step) => step,
            Err(error) => {
                handle_generation_error(generation_control, generator, entity, error);
                return;
            }
        };
        if status == GenerationStatus::Done {
            handle_generation_done(generation_control, generator, entity, 1);
            return;
        }
        let has_assets = |model| void_cells.is_none_or(|void_cells| !void_cells.contains(model));
        let is_visible = cells
            .iter()
            .any(|cell| has_assets(&cell.model_instance.model_index));
        if is_visible || !generation_control.skip_void_cells {
            return;
        }
    }
}
