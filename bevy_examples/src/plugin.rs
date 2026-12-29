use std::marker::PhantomData;

use bevy::app::{App, Plugin, PreUpdate, Startup, Update};
use bevy::color::palettes::css::{GREEN, YELLOW_GREEN};
use bevy::color::{Alpha, Color};
use bevy::ecs::component::Component;
use bevy::ecs::message::Messages;
use bevy::ecs::query::With;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::input::common_conditions::input_just_pressed;
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::{MouseButton, MouseWheel};
use bevy::input::ButtonInput;
use bevy::math::Vec3;
use bevy::prelude::*;
use bevy::text::{LineBreak, TextFont, TextLayout, TextSpan};
use bevy::ui::{BackgroundColor, Node, PositionType, UiRect, Val};
use bevy_ghx_proc_gen::assets::BundleInserter;
use bevy_ghx_proc_gen::bevy_egui::{self, EguiPlugin};
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::markers::MarkersGroup;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::{
    toggle_debug_grids_visibilities, toggle_grid_markers_visibilities, GridDebugPlugin,
};
use bevy_ghx_proc_gen::debug_plugin::cursor::{CursorsOverlaysRoot, CursorsPanelRoot};
use bevy_ghx_proc_gen::debug_plugin::egui_editor::{
    paint, toggle_editor, update_painting_state, EditorContext,
};
use bevy_ghx_proc_gen::debug_plugin::generation::{
    GenerationControl, GenerationControlStatus, GenerationViewMode,
};
use bevy_ghx_proc_gen::debug_plugin::{DebugPluginConfig, ProcGenDebugPlugins};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use bevy_ghx_proc_gen::{insert_bundle_from_resource_to_spawned_cells, CellBundleToClone};

use crate::anim::{
    animate_spawn, ease_in_cubic, SpawnAnimation, SpawnAnimationDuration, SpawnStyle,
};

pub struct ProcGenExamplesPlugin<C: CoordinateSystem, A: BundleInserter> {
    generation_view_mode: GenerationViewMode,
    spawn_animation: SpawnAnimation,
    typestate: PhantomData<(C, A)>,
}

impl<C: CoordinateSystem, A: BundleInserter> ProcGenExamplesPlugin<C, A> {
    pub fn new(generation_view_mode: GenerationViewMode, assets_scale: Vec3) -> Self {
        Self {
            generation_view_mode,
            spawn_animation: SpawnAnimation::new(
                SpawnStyle::Grow,
                DEFAULT_SPAWN_ANIMATION_DURATION,
                assets_scale,
                ease_in_cubic,
            ),
            typestate: PhantomData,
        }
    }

    /// Changes how the assets of a new cell appear. By default, they grow.
    pub fn with_spawn_animation(self, spawn_animation: SpawnAnimation) -> Self {
        Self {
            spawn_animation,
            ..self
        }
    }
}

const DEFAULT_SPAWN_ANIMATION_DURATION: f32 = 0.6;
const FAST_SPAWN_ANIMATION_DURATION: f32 = 0.1;

impl<C: CoordinateSystem, A: BundleInserter> Plugin for ProcGenExamplesPlugin<C, A> {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MeshPickingPlugin,
            EguiPlugin::default(),
            GridDebugPlugin::<C>::new(),
            ProcGenDebugPlugins::<C, A> {
                config: DebugPluginConfig {
                    generation_view_mode: self.generation_view_mode,
                    ..default()
                },
                ..default()
            },
        ));
        app.insert_resource(SpawnAnimationDuration(self.spawn_animation.duration_sec));
        app.insert_resource(CellBundleToClone(self.spawn_animation.clone()));
        app.add_systems(
            Startup,
            (setup_examples_ui, customize_grid_markers_gizmos_config),
        );
        app.add_systems(
            Update,
            (
                insert_bundle_from_resource_to_spawned_cells::<SpawnAnimation>,
                animate_spawn,
                (
                    toggle_visibility::<ExamplesUiRoot>,
                    toggle_visibility::<CursorsPanelRoot>,
                    toggle_visibility::<CursorsOverlaysRoot>,
                    toggle_editor,
                )
                    .run_if(input_just_pressed(KeyCode::F1)),
                toggle_debug_grids_visibilities.run_if(input_just_pressed(KeyCode::F2)),
                toggle_grid_markers_visibilities.run_if(input_just_pressed(KeyCode::F3)),
                update_generation_control_ui,
                // Quick adjust of the slowish spawn animation to be more snappy when painting
                adjust_spawn_animation_when_painting
                    .after(update_painting_state::<C>)
                    .before(paint::<C>),
            ),
        );
        // Quick & dirty: silence bevy events when using an egui window
        app.add_systems(
            PreUpdate,
            absorb_egui_inputs
                .after(bevy_egui::input::write_egui_input_system)
                .before(bevy_egui::begin_pass_system),
        );
    }
}

pub fn toggle_visibility<T: Component>(mut visibilities: Query<&mut Visibility, With<T>>) {
    for mut vis in &mut visibilities {
        *vis = match *vis {
            Visibility::Hidden => Visibility::Visible,
            _ => Visibility::Hidden,
        };
    }
}

pub fn customize_grid_markers_gizmos_config(mut config_store: ResMut<GizmoConfigStore>) {
    let markers_config = config_store.config_mut::<MarkersGroup>().0;
    // Make them appear on top of everything else
    markers_config.depth_bias = -1.0;
}

pub fn adjust_spawn_animation_when_painting(
    editor_context: Res<EditorContext>,
    normal_duration: Res<SpawnAnimationDuration>,
    mut spawn_animation: ResMut<CellBundleToClone<SpawnAnimation>>,
) {
    if editor_context.painting {
        spawn_animation.0.duration_sec = FAST_SPAWN_ANIMATION_DURATION;
    } else {
        spawn_animation.0.duration_sec = normal_duration.0;
    }
}

pub const DEFAULT_EXAMPLES_FONT_SIZE: f32 = 14.;

/// Marks the root of the UI, to show or hide it.
#[derive(Component)]
pub struct ExamplesUiRoot;

#[derive(Component)]
pub struct GenerationControlText;

pub fn setup_examples_ui(mut commands: Commands, view_mode: Res<GenerationViewMode>) {
    let ui_root = commands
        .spawn((
            ExamplesUiRoot,
            Node {
                left: Val::Percent(1.),
                height: Val::Vh(100.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    let mut keybindings_text = "Toggles:\n\
        'F1' Show/hide UI\n\
        'F2' Show/hide grid\n\
        'F3' Show/hide markers\n\
        \n\
        Selection:\n\
       'Click' Select\n\
       'x/y/z'+'Left/Right' Move selection\n\
       'Esc' Deselect\n\
       'Tab' Switch active grid\n"
        .to_string();

    if *view_mode == GenerationViewMode::StepByStepManual {
        keybindings_text.push_str(
            "\nGeneration:\n\
            'Down' Generate 1 step\n\
            'Up' Generate while pressed",
        );
    }
    let keybindings_ui_background = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(1.),
                padding: UiRect {
                    left: Val::Px(6.),
                    right: Val::Px(6.),
                    top: Val::Px(6.),
                    bottom: Val::Px(6.),
                },
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(0.6)),
            Pickable::IGNORE,
        ))
        .id();
    let keybindings_ui = commands
        .spawn((
            Node {
                position_type: PositionType::Relative,
                ..default()
            },
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextFont::from_font_size(DEFAULT_EXAMPLES_FONT_SIZE),
            Text(keybindings_text),
            Pickable::IGNORE,
        ))
        .id();
    let status_ui = commands
        .spawn((
            GenerationControlText,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Percent(1.),
                ..default()
            },
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextFont::from_font_size(DEFAULT_EXAMPLES_FONT_SIZE),
            Pickable::IGNORE,
            Text("".into()),
        ))
        .with_child((
            TextSpan::new("\nGeneration control status: "),
            TextFont::from_font_size(DEFAULT_EXAMPLES_FONT_SIZE),
        ))
        .with_child((
            TextSpan::new(""),
            TextFont::from_font_size(DEFAULT_EXAMPLES_FONT_SIZE),
        ))
        .with_child((
            TextSpan::new(""),
            TextFont::from_font_size(DEFAULT_EXAMPLES_FONT_SIZE),
        ))
        .with_child((
            TextSpan::new(format!("\nGenerationViewMode: {:?}", *view_mode)),
            TextFont::from_font_size(DEFAULT_EXAMPLES_FONT_SIZE),
        ))
        .id();
    commands
        .entity(ui_root)
        .add_child(keybindings_ui_background);
    commands
        .entity(keybindings_ui_background)
        .add_child(keybindings_ui);
    commands.entity(ui_root).add_child(status_ui);
}

pub const GENERATION_CONTROL_STATUS_TEXT_SECTION_ID: usize = 1;
pub const GENERATION_CONTROL_TEXT_SECTION_ID: usize = 2;
pub const GENERATION_VIEW_MODE_TEXT_SECTION_ID: usize = 3;

pub fn update_generation_control_ui(
    mut writer: TextUiWriter,
    gen_control: Res<GenerationControl>,
    mut query: Query<Entity, With<GenerationControlText>>,
) {
    for text_entity in &mut query {
        let (text, color) = match gen_control.status {
            GenerationControlStatus::Ongoing => ("Ongoing ('Space' to pause)".into(), GREEN.into()),
            GenerationControlStatus::Paused => {
                ("Paused ('Space' to unpause)".into(), YELLOW_GREEN.into())
            }
        };
        *writer.text(text_entity, GENERATION_CONTROL_STATUS_TEXT_SECTION_ID) = text;
        *writer.color(text_entity, GENERATION_CONTROL_STATUS_TEXT_SECTION_ID) = color;

        * writer.text(text_entity, GENERATION_CONTROL_TEXT_SECTION_ID)=  format!(
            "\nGenerationControl: skip_void_cells: {}, pause_when_done: {}, pause_on_error: {}, pause_on_reinitialize: {}",
            gen_control.skip_void_cells,
            gen_control.pause_when_done,
            gen_control.pause_on_error,
            gen_control.pause_on_reinitialize
        );
    }
}

// Quick & dirty: silence bevy events when using an egui window
fn absorb_egui_inputs(
    mut contexts: bevy_egui::EguiContexts,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut mouse_wheel: ResMut<Messages<MouseWheel>>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if ctx.egui_wants_pointer_input() || ctx.is_pointer_over_egui() {
        mouse.reset_all();
        mouse_wheel.clear();
    }
    Ok(())
}
