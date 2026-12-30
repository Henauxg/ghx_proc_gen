use std::marker::PhantomData;

use bevy::app::{App, Plugin, PostUpdate, PreUpdate, Startup, Update};
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Res, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseButton};
use bevy::input::{ButtonInput, InputSystems};
use bevy::math::Vec3;
use bevy::prelude::{default, MeshPickingPlugin};
use bevy_ghx_proc_gen::assets::BundleInserter;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::markers::MarkersGroup;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::GridDebugPlugin;
use bevy_ghx_proc_gen::debug_plugin::editor::{paint, update_painting_state, EditorContext};
use bevy_ghx_proc_gen::debug_plugin::generation::GenerationViewMode;
use bevy_ghx_proc_gen::debug_plugin::tools_panel::is_pointer_over_tools_panel;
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
        app.add_systems(Startup, customize_grid_markers_gizmos_config);
        app.add_systems(
            Update,
            (
                insert_bundle_from_resource_to_spawned_cells::<SpawnAnimation>,
                animate_spawn,
            ),
        );
        app.add_systems(
            PreUpdate,
            ignore_mouse
                .after(InputSystems)
                .run_if(is_pointer_over_tools_panel),
        );
        app.add_systems(
            PostUpdate,
            // Quick adjust of the slowish spawn animation to be more snappy when painting
            adjust_spawn_animation_when_painting
                .after(update_painting_state::<C>)
                .before(paint::<C>),
        );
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

/// Makes the camera ignore the wheel and new presses of the mouse. It still sees the end of a press,
/// so that it can release the mouse.
fn ignore_mouse(
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
) {
    let new_buttons: Vec<MouseButton> = mouse.get_just_pressed().copied().collect();
    for button in new_buttons {
        mouse.clear_just_pressed(button);
    }
    *scroll = AccumulatedMouseScroll::default();
}
