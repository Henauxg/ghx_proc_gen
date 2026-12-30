//! Keeps the panel up to date, and applies what the user changes in it.

use bevy::asset::AssetServer;
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::observer::On;
use bevy::ecs::query::{Has, With};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::controls::OptionIndex;
use bevy::ui::widget::{ImageNode, Text};
use bevy::ui::{percent, BackgroundColor, Checked, Display, InteractionDisabled, Node, Selected};
use bevy::ui_widgets::{SetSelected, ValueChange};
use ghx_proc_gen::generator::Generator;
use ghx_proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;
use ghx_proc_gen::ghx_grid::rotation::GridRotation;

use crate::debug_plugin::cursor::{Cursor, CursorInfo, SelectCursor};
use crate::debug_plugin::editor::EditorContext;
use crate::debug_plugin::generation::{
    is_failed, ActiveGeneration, ErrorMarkers, GenerationControl, GenerationControlStatus,
    GenerationViewMode, StepByStepTimed,
};
use crate::debug_plugin::plugin::ProcGenKeyBindings;

use super::layout::{axis_key_names, key_name, PAUSE_ICON, PLAY_ICON};

/// What the panel shows about the active generator, whatever its coordinate system.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GenerationSummary(pub(super) Option<GenerationCounts>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GenerationCounts {
    cells: usize,
    cells_left: usize,
    models: usize,
    variations: usize,
    is_failed: bool,
}

impl GenerationSummary {
    fn is_failed(&self) -> bool {
        self.0.is_some_and(|counts| counts.is_failed)
    }

    /// Returns whether the user cannot paint, because the generation is done or failed.
    pub(super) fn is_over(&self) -> bool {
        self.is_failed() || self.0.is_some_and(|counts| counts.cells_left == 0)
    }

    fn state(&self, control: &GenerationControl) -> GenerationState {
        match self.0 {
            None => GenerationState::Missing,
            _ if control.status == GenerationControlStatus::Ongoing => GenerationState::Running,
            Some(counts) if counts.is_failed => GenerationState::Failed,
            Some(counts) if counts.cells_left == 0 => GenerationState::Done,
            Some(_) => GenerationState::Paused,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GenerationState {
    Missing,
    Paused,
    Running,
    Done,
    Failed,
}

impl GenerationState {
    fn name(self) -> &'static str {
        match self {
            Self::Missing => "No generator",
            Self::Paused => "Paused",
            Self::Running => "Running",
            Self::Done => "Done",
            Self::Failed => "Failed",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Missing => Color::srgb(0.5, 0.5, 0.5),
            Self::Paused => Color::srgb(0.88, 0.65, 0.23),
            Self::Running | Self::Done => Color::srgb(0.5, 0.76, 0.25),
            Self::Failed => Color::srgb(0.87, 0.3, 0.3),
        }
    }
}

/// Clears the summary if there is no active generator. [`read_generation`] updates it otherwise.
pub(super) fn forget_summary(
    active_generation: Res<ActiveGeneration>,
    mut summary: ResMut<GenerationSummary>,
) {
    if active_generation.0.is_none() && summary.0.is_some() {
        summary.0 = None;
    }
}

pub(super) fn read_generation<C: CoordinateSystem>(
    active_generation: Res<ActiveGeneration>,
    generators: Query<(&Generator<C>, &RegularGrid<C>, Option<&ErrorMarkers>)>,
    mut summary: ResMut<GenerationSummary>,
) {
    use bevy::ecs::change_detection::DetectChangesMut;

    let Some(entity) = active_generation.0 else {
        return;
    };
    let Ok((generator, grid, error_markers)) = generators.get(entity) else {
        return;
    };
    let rules = generator.rules();
    summary.set_if_neq(GenerationSummary(Some(GenerationCounts {
        cells: grid.cell_count(),
        cells_left: generator.cells_left(),
        models: rules.original_models_count(),
        variations: rules.models_count(),
        is_failed: is_failed(error_markers),
    })));
}

/// The texts of the panel that change.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanelText {
    #[default]
    State,
    Run,
    Cells,
    Position,
    Index,
    Cell,
    Rules,
    Hint,
    Brush,
}

pub(super) fn update_texts(
    summary: Res<GenerationSummary>,
    control: Res<GenerationControl>,
    editor: Res<EditorContext>,
    keys: Res<ProcGenKeyBindings>,
    selection: Query<(&Cursor, &CursorInfo), With<SelectCursor>>,
    mut texts: Query<(&PanelText, &mut Text, &mut Node)>,
) {
    let selection = selection.single().ok();
    let selected = selection.and_then(|(cursor, info)| cursor.0.map(|cell| (cell, info)));
    for (kind, mut text, mut node) in &mut texts {
        let new_text = match kind {
            PanelText::State => summary.state(&control).name().to_owned(),
            PanelText::Run => match control.status {
                GenerationControlStatus::Ongoing => "Pause".to_owned(),
                GenerationControlStatus::Paused => "Run".to_owned(),
            },
            PanelText::Cells => summary.0.map_or_else(String::new, |counts| {
                let generated = counts.cells - counts.cells_left;
                format!("{generated} of {} cells", counts.cells)
            }),
            PanelText::Position => selected.map_or_else(
                || {
                    format!(
                        "Click a model or press {} to select a cell.",
                        key_name(keys.switch_grid)
                    )
                },
                |(cell, _)| cell.position.to_string(),
            ),
            PanelText::Index => {
                selected.map_or_else(String::new, |(cell, _)| format!("(index {})", cell.index))
            }
            PanelText::Cell => selected.map_or_else(String::new, |(_, info)| describe_models(info)),
            PanelText::Rules => summary.0.map_or_else(String::new, |counts| {
                format!("{} models, {} variations", counts.models, counts.variations)
            }),
            PanelText::Hint => hint(&summary, selected.is_some(), &editor, &keys),
            PanelText::Brush => editor
                .model_brush
                .as_ref()
                .map_or_else(String::new, |brush| {
                    let rotation = rotation_name(brush.instance.rotation);
                    format!("{}, {rotation}", brush.info.name)
                }),
        };
        // An empty line would leave a gap.
        let display = if new_text.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        if text.0 != new_text {
            text.0 = new_text;
        }
    }
}

fn describe_models(info: &CursorInfo) -> String {
    match info.models_variations.as_slice() {
        [] => "No model fits here".to_owned(),
        models => {
            if let [model] = models {
                if let [rotation] = model.rotations.as_slice() {
                    return format!("{}, {}", model.info.name, rotation_name(*rotation));
                }
            }
            let ending = if models.len() == 1 { "" } else { "s" };
            format!(
                "{} possible model{ending}, {} variations",
                models.len(),
                info.total_models_count
            )
        }
    }
}

/// Says what the user can do with the models.
fn hint(
    summary: &GenerationSummary,
    is_cell_selected: bool,
    editor: &EditorContext,
    keys: &ProcGenKeyBindings,
) -> String {
    if summary.is_failed() {
        "Painting is off: the generation failed.".to_owned()
    } else if summary.is_over() {
        "Painting is off: every cell has its model.".to_owned()
    } else if !is_cell_selected {
        "Select a cell to see its possible models.".to_owned()
    } else if editor.model_brush.is_none() {
        "Choose a model to paint with.".to_owned()
    } else {
        // The cells to paint only appear with these keys.
        let axes = axis_key_names(keys);
        format!("Hold {axes} and click a cell to paint it.")
    }
}

/// Returns a rotation in degrees.
pub(super) fn rotation_name(rotation: GridRotation) -> String {
    format!("{}°", rotation.rad().to_degrees().round())
}

/// Marks the row that shows the brush.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct BrushRow;

/// Marks the dot beside the name of the state.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct StateDot;

/// Marks the bar that grows with the number of generated cells.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct ProgressBar;

/// Marks the icon of the button that runs or pauses the generation.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct RunIcon;

pub(super) fn update_state(
    summary: Res<GenerationSummary>,
    control: Res<GenerationControl>,
    editor: Res<EditorContext>,
    assets: Res<AssetServer>,
    mut dots: Query<&mut BackgroundColor, With<StateDot>>,
    mut nodes: Query<(&mut Node, Has<ProgressBar>, Has<BrushRow>)>,
    mut icons: Query<&mut ImageNode, With<RunIcon>>,
) {
    use bevy::ecs::change_detection::DetectChangesMut;

    let color = BackgroundColor(summary.state(&control).color());
    for mut dot in &mut dots {
        dot.set_if_neq(color);
    }
    let progress = summary.0.map_or(0.0, |counts| {
        let generated = counts.cells - counts.cells_left;
        100.0 * generated as f32 / counts.cells.max(1) as f32
    });
    let is_brush_shown = editor.model_brush.is_some() && !summary.is_over();
    for (mut node, is_progress_bar, is_brush_row) in &mut nodes {
        if is_progress_bar && node.width != percent(progress) {
            node.width = percent(progress);
        }
        let display = if is_brush_shown {
            Display::Flex
        } else {
            Display::None
        };
        if is_brush_row && node.display != display {
            node.display = display;
        }
    }
    let icon = match control.status {
        GenerationControlStatus::Ongoing => PAUSE_ICON,
        GenerationControlStatus::Paused => PLAY_ICON,
    };
    let icon = assets.load(icon);
    for mut image in &mut icons {
        if image.image != icon {
            image.image = icon.clone();
        }
    }
}

/// The buttons that control the generation.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanelButton {
    #[default]
    Run,
    Step,
    Restart,
}

pub(super) fn update_buttons(
    mut commands: Commands,
    summary: Res<GenerationSummary>,
    control: Res<GenerationControl>,
    view_mode: Res<GenerationViewMode>,
    buttons: Query<(Entity, &PanelButton, Has<InteractionDisabled>)>,
) {
    let state = summary.state(&control);
    let is_manual = *view_mode == GenerationViewMode::StepByStepManual;
    for (entity, button, is_disabled) in &buttons {
        let can_use = match (button, state) {
            (_, GenerationState::Missing) => false,
            // A finished generation starts again.
            (PanelButton::Run | PanelButton::Restart, _) => true,
            (PanelButton::Step, GenerationState::Done) => false,
            // In the manual mode, the generation waits for each step while it runs.
            (PanelButton::Step, GenerationState::Running) => is_manual,
            (PanelButton::Step, _) => true,
        };
        if can_use && is_disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        } else if !can_use && !is_disabled {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
}

/// The switches for the settings of [`GenerationControl`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SettingSwitch {
    #[default]
    SkipVoidCells,
    PauseWhenDone,
    PauseOnError,
    PauseOnRestart,
}

impl SettingSwitch {
    fn is_on(self, control: &GenerationControl) -> bool {
        match self {
            Self::SkipVoidCells => control.skip_void_cells,
            Self::PauseWhenDone => control.pause_when_done,
            Self::PauseOnError => control.pause_on_error,
            Self::PauseOnRestart => control.pause_on_reinitialize,
        }
    }

    fn set(self, control: &mut GenerationControl, is_on: bool) {
        let setting = match self {
            Self::SkipVoidCells => &mut control.skip_void_cells,
            Self::PauseWhenDone => &mut control.pause_when_done,
            Self::PauseOnError => &mut control.pause_on_error,
            Self::PauseOnRestart => &mut control.pause_on_reinitialize,
        };
        *setting = is_on;
    }
}

pub(super) fn change_setting(
    change: On<ValueChange<bool>>,
    switches: Query<&SettingSwitch>,
    mut control: ResMut<GenerationControl>,
) {
    if let Ok(switch) = switches.get(change.source) {
        switch.set(&mut control, change.value);
    }
}

pub(super) fn update_switches(
    mut commands: Commands,
    control: Res<GenerationControl>,
    switches: Query<(Entity, &SettingSwitch, Has<Checked>)>,
) {
    for (entity, switch, is_checked) in &switches {
        let is_on = switch.is_on(&control);
        if is_on && !is_checked {
            commands.entity(entity).insert(Checked);
        } else if !is_on && is_checked {
            commands.entity(entity).remove::<Checked>();
        }
    }
}

/// Marks the menu of the view modes.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct ViewModeSelect;

/// The rows of the menu: each [`GenerationViewMode`], without its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ViewModeRow {
    Timed,
    Manual,
    Final,
}

impl ViewModeRow {
    /// In the order of the menu.
    pub(super) const ALL: [Self; 3] = [Self::Timed, Self::Manual, Self::Final];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Timed => "Step by step, timed",
            Self::Manual => "Step by step, by hand",
            Self::Final => "Whole grid at once",
        }
    }
}

impl From<GenerationViewMode> for ViewModeRow {
    fn from(view_mode: GenerationViewMode) -> Self {
        match view_mode {
            GenerationViewMode::StepByStepTimed { .. } => Self::Timed,
            GenerationViewMode::StepByStepManual => Self::Manual,
            GenerationViewMode::Final => Self::Final,
        }
    }
}

pub(super) fn choose_view_mode(
    change: On<ValueChange<Entity>>,
    rows: Query<&OptionIndex>,
    timed: Res<StepByStepTimed>,
    mut view_mode: ResMut<GenerationViewMode>,
) {
    let row = rows.get(change.value).ok();
    let Some(&row) = row.and_then(|row| ViewModeRow::ALL.get(row.0)) else {
        return;
    };
    // The menu follows a change from the app, which can have other values.
    if row == ViewModeRow::from(*view_mode) {
        return;
    }
    let new_mode = match row {
        ViewModeRow::Timed => GenerationViewMode::StepByStepTimed {
            steps_count: timed.steps_count,
            interval: timed.timer.duration(),
        },
        ViewModeRow::Manual => GenerationViewMode::StepByStepManual,
        ViewModeRow::Final => GenerationViewMode::Final,
    };
    *view_mode = new_mode;
}

/// Selects the row of the view mode if something else than the menu changed it.
pub(super) fn update_view_mode(
    mut commands: Commands,
    view_mode: Res<GenerationViewMode>,
    selects: Query<Entity, With<ViewModeSelect>>,
    children: Query<&Children>,
    rows: Query<(&OptionIndex, Has<Selected>)>,
) {
    let current = ViewModeRow::from(*view_mode);
    for select in &selects {
        let row = children.iter_descendants(select).find(|&entity| {
            rows.get(entity).is_ok_and(|(row, is_selected)| {
                ViewModeRow::ALL.get(row.0) == Some(&current) && !is_selected
            })
        });
        if let Some(row) = row {
            commands.trigger(SetSelected {
                entity: select,
                row,
            });
        }
    }
}
