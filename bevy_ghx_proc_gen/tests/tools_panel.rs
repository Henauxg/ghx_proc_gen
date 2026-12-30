//! The panel "Generation tools", with a real layout and a simulated mouse, but without a window and
//! without a GPU.
#![cfg(test)]
#![cfg(feature = "tools-panel")]

use std::thread;
use std::time::{Duration, Instant};

use bevy::app::{App, PostStartup};
use bevy::asset::AssetServer;
use bevy::camera::visibility::InheritedVisibility;
use bevy::camera::{Camera, Camera2d, NormalizedRenderTarget};
use bevy::ecs::bundle::Bundle;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::system::ResMut;
use bevy::feathers::controls::ButtonVariant;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::ButtonState;
use bevy::log::LogPlugin;
use bevy::math::Vec2;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::widget::{ImageNode, Text};
use bevy::ui::{
    Checked, ComputedNode, ComputedUiTargetCamera, InteractionDisabled, Selected,
    UiGlobalTransform, UiScale, UiTargetCamera,
};
use bevy::window::{PrimaryWindow, WindowRef};
use bevy::winit::WinitPlugin;
use bevy::DefaultPlugins;
use bevy_ghx_proc_gen::debug_plugin::editor::EditorContext;
use bevy_ghx_proc_gen::debug_plugin::generation::{
    ActiveGeneration, GenerationControl, GenerationControlStatus, GenerationViewMode,
};
use bevy_ghx_proc_gen::debug_plugin::tools_panel::{
    is_pointer_over_tools_panel, ToolsPanelConfig, ToolsPanelRoot,
};
use bevy_ghx_proc_gen::debug_plugin::{DebugPluginConfig, ProcGenDebugRunnerPlugin};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::ModelCollection;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{
    SocketCollection, SocketsCartesian2D, SocketsCartesian3D,
};
use bevy_ghx_proc_gen::proc_gen::generator::{Generator, Persistence, RngMode};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::{Cartesian2D, Cartesian3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::grid::CellIndex;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;

const LONG_NAME: &str = "a_model_with_a_name_that_is_much_too_long_for_the_panel";
const CELLS: usize = 12;
const FRAME: Duration = Duration::from_millis(20);
/// Only a failing test waits this long.
const LOADING_TIMEOUT: Duration = Duration::from_secs(60);

/// An app with the panel and a generator.
struct Panel {
    app: App,
    generator: Entity,
}

/// Creates a row of 12 cells. Two models fit everywhere: "post", which can turn, and one with a
/// long name.
fn new_generator() -> (
    RegularGrid<Cartesian3D>,
    Generator<Cartesian3D>,
    impl Bundle,
) {
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::new();
    models
        .create(SocketsCartesian3D::Mono(socket))
        .with_all_rotations()
        .with_name("post");
    models
        .create(SocketsCartesian3D::Mono(socket))
        .with_name(LONG_NAME);
    let grid = RegularGrid::new_cartesian_3d(CELLS as u32, 1, 1);
    let mut builder = GeneratorBuilder::new()
        .with_rules(
            RulesBuilder::new_cartesian_3d(models, sockets)
                .build()
                .unwrap(),
        )
        .with_grid(grid.clone())
        .with_rng(RngMode::Seeded(1));
    let observer = builder.add_queued_observer();
    (grid, builder.build().unwrap(), observer)
}

fn debug_plugin<C: CoordinateSystem>(
    generation_view_mode: GenerationViewMode,
) -> ProcGenDebugRunnerPlugin<C> {
    ProcGenDebugRunnerPlugin {
        config: DebugPluginConfig {
            generation_view_mode,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn debug_plugin_without_panel<C: CoordinateSystem>(
    view_mode: GenerationViewMode,
) -> ProcGenDebugRunnerPlugin<C> {
    let mut plugin = debug_plugin(view_mode);
    plugin.config.has_tools_panel = false;
    plugin
}

/// Creates an app without a window and without a GPU.
fn new_app() -> App {
    use bevy::app::PluginGroup;

    let no_gpu = WgpuSettings {
        backends: None,
        ..Default::default()
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .build()
            .disable::<WinitPlugin>()
            .disable::<LogPlugin>()
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(no_gpu)),
                ..Default::default()
            }),
    )
    .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
    app
}

/// Adds a square grid of 5 cells with two models that fit everywhere, "water" and "land".
fn add_square_grid(app: &mut App) -> Entity {
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::new();
    for name in ["water", "land"] {
        models
            .create(SocketsCartesian2D::Mono(socket))
            .with_name(name);
    }
    let grid = RegularGrid::new_cartesian_2d(5, 1);
    let rules = RulesBuilder::new_cartesian_2d(models, sockets);
    let mut builder = GeneratorBuilder::new()
        .with_rules(rules.build().unwrap())
        .with_grid(grid.clone());
    let observer = builder.add_queued_observer();
    let generator = builder.build().unwrap();
    app.world_mut().spawn((grid, generator, observer)).id()
}

impl Panel {
    fn new(view_mode: GenerationViewMode) -> Self {
        let mut app = new_app();
        app.add_plugins(debug_plugin::<Cartesian3D>(view_mode));
        Self::start(app)
    }

    /// Adds a camera and a generator, and waits for the panel.
    fn start(mut app: App) -> Self {
        app.finish();
        app.cleanup();
        app.world_mut().spawn(Camera2d);
        let generator = app.world_mut().spawn(new_generator()).id();
        let mut panel = Self { app, generator };
        // The fonts load on other threads.
        panel.wait_until(|panel| panel.find("Restart").is_some());
        panel.wait();
        panel
    }

    /// Runs frames until something that happens on other threads is done.
    #[track_caller]
    fn wait_until(&mut self, mut is_done: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        self.app.update();
        while !is_done(self) {
            assert!(start.elapsed() < LOADING_TIMEOUT, "nothing happens");
            thread::sleep(Duration::from_millis(5));
            self.app.update();
        }
    }

    /// Runs enough frames for new widgets to appear and to get their size.
    fn wait(&mut self) {
        for _ in 0..4 {
            self.app.update();
        }
    }

    /// Returns the entity and the size of a visible text.
    fn find(&mut self, text: &str) -> Option<(Entity, Vec2)> {
        let world = self.app.world_mut();
        let mut query = world.query::<(Entity, &Text, &ComputedNode, &InheritedVisibility)>();
        let mut texts = query.iter(world);
        let found = texts.find(|(_, found, node, visibility)| {
            found.0 == text && node.size().x > 0.0 && visibility.get()
        });
        found.map(|(entity, _, node, _)| (entity, node.size()))
    }

    /// Returns the entities of the visible texts with these words.
    fn find_all(&mut self, text: &str) -> Vec<Entity> {
        let world = self.app.world_mut();
        let mut query = world.query::<(Entity, &Text, &ComputedNode, &InheritedVisibility)>();
        let texts = query.iter(world);
        let found = texts.filter(|(_, found, node, visibility)| {
            found.0 == text && node.size().x > 0.0 && visibility.get()
        });
        found.map(|(entity, ..)| entity).collect()
    }

    /// Returns whether a text or one of its ancestors has the component `T`.
    fn has_around<T: Component>(&mut self, text: &str) -> bool {
        let (mut entity, _) = self.find(text).unwrap();
        let world = self.app.world();
        while world.get::<T>(entity).is_none() {
            let Some(parent) = world.get::<ChildOf>(entity) else {
                return false;
            };
            entity = parent.parent();
        }
        true
    }

    fn center(&self, entity: Entity) -> Vec2 {
        let world = self.app.world();
        let transform = world.get::<UiGlobalTransform>(entity).unwrap();
        transform.translation
            * world
                .get::<ComputedNode>(entity)
                .unwrap()
                .inverse_scale_factor()
    }

    fn point(&mut self, position: Vec2, action: PointerAction) {
        let world = self.app.world_mut();
        let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let window = WindowRef::Entity(windows.single(world).unwrap());
        let target = NormalizedRenderTarget::Window(window.normalize(None).unwrap());
        let location = Location { target, position };
        world.write_message(PointerInput::new(PointerId::Mouse, location, action));
        self.app.update();
    }

    fn click_at(&mut self, position: Vec2) {
        self.point(position, PointerAction::Move { delta: Vec2::ONE });
        self.point(position, PointerAction::Press(PointerButton::Primary));
        self.point(position, PointerAction::Release(PointerButton::Primary));
        self.wait();
    }

    fn click(&mut self, text: &str) {
        let (entity, _) = self.find(text).unwrap_or_else(|| panic!("no text {text}"));
        self.click_at(self.center(entity));
    }

    /// Clicks on the widget at the right of a text.
    fn click_beside(&mut self, text: &str) {
        let (entity, _) = self.find(text).unwrap();
        let world = self.app.world();
        let row = world.get::<ChildOf>(entity).unwrap().parent();
        let widgets = world.get::<Children>(row).unwrap();
        self.click_at(self.center(*widgets.last().unwrap()));
    }

    fn press_keys(&mut self, keys: &[(KeyCode, Key)]) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            for (key_code, logical_key) in keys {
                let world = self.app.world_mut();
                let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
                let window = windows.single(world).unwrap();
                world.write_message(KeyboardInput {
                    key_code: *key_code,
                    logical_key: logical_key.clone(),
                    state,
                    text: None,
                    repeat: false,
                    window,
                });
            }
            self.app.update();
        }
        self.wait();
    }

    fn cells_left(&self) -> usize {
        let world = self.app.world();
        let generator = world.get::<Generator<Cartesian3D>>(self.generator);
        generator.unwrap().cells_left()
    }

    fn control(&self) -> &GenerationControl {
        self.app.world().resource()
    }

    fn is_running(&self) -> bool {
        self.control().status == GenerationControlStatus::Ongoing
    }

    fn view_mode(&self) -> GenerationViewMode {
        *self.app.world().resource()
    }

    /// Returns the name and the rotation, in degrees, of the brush.
    fn brush(&self) -> Option<(String, f32)> {
        let editor = self.app.world().resource::<EditorContext>();
        let brush = editor.model_brush.as_ref()?;
        let degrees = brush.instance.rotation.rad().to_degrees().round();
        Some((brush.info.name.to_string(), degrees))
    }
}

#[test]
fn the_buttons_control_the_generation() {
    let mut panel = Panel::new(GenerationViewMode::StepByStepManual);
    assert!(panel.find("Paused").is_some());
    assert!(panel.find("0 of 12 cells").is_some());

    panel.click("Step");
    assert_eq!(panel.cells_left(), CELLS - 1);
    assert!(panel.find("1 of 12 cells").is_some());
    assert!(!panel.is_running());

    panel.click("Run");
    assert!(panel.is_running());
    assert!(panel.find("Running").is_some());
    panel.click("Pause");
    assert!(!panel.is_running());

    panel.click("Restart");
    assert_eq!(panel.cells_left(), CELLS);

    for _ in 0..CELLS {
        panel.click("Step");
    }
    assert!(panel.find("Done").is_some());
    assert!(panel.has_around::<InteractionDisabled>("Step"));
    panel.click("Step");
    assert_eq!(panel.cells_left(), 0, "a finished grid stays");
    panel.click("Restart");
    assert_eq!(panel.cells_left(), CELLS);
    assert!(!panel.has_around::<InteractionDisabled>("Step"));
}

#[test]
fn a_clicked_button_leaves_the_keyboard_to_the_shortcuts() {
    let space = [(KeyCode::Space, Key::Space)];
    let mut panel = Panel::new(GenerationViewMode::StepByStepManual);
    panel.click("Run");
    assert!(panel.is_running());
    panel.press_keys(&space);
    assert!(!panel.is_running());
    panel.press_keys(&space);
    assert!(panel.is_running());
}

#[test]
fn the_view_can_change_while_the_app_runs() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    panel.click("Whole grid at once");
    // The menu uses the keyboard.
    panel.press_keys(&[(KeyCode::ArrowDown, Key::ArrowDown)]);
    assert_eq!(panel.cells_left(), CELLS);

    // The keyboard is now on the first row of the menu. A click on that same row would only remove
    // the outline that Bevy draws around it.
    panel.click("Step by step, by hand");
    assert_eq!(panel.view_mode(), GenerationViewMode::StepByStepManual);
    panel.click("Step by step, by hand");
    panel.click("Step by step, timed");
    let GenerationViewMode::StepByStepTimed { steps_count, .. } = panel.view_mode() else {
        panic!("{:?}", panel.view_mode());
    };
    assert_eq!(steps_count, 1);
    assert_eq!(panel.cells_left(), CELLS);
    panel.press_keys(&[(KeyCode::ArrowDown, Key::ArrowDown)]);
    assert_eq!(panel.cells_left(), CELLS - 1, "the menu is closed");
    panel.click("Run");
    let cells_left = panel.cells_left();
    assert!((1..CELLS - 1).contains(&cells_left), "{cells_left}");

    // The menu follows a change from the app.
    panel
        .app
        .world_mut()
        .insert_resource(GenerationViewMode::Final);
    panel.wait();
    assert_eq!(panel.cells_left(), 0);
    assert!(panel.find("Whole grid at once").is_some());
    assert!(panel.find("Step by step, timed").is_none());
}

#[test]
fn the_switches_change_the_settings() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    assert!(panel.control().pause_on_error);
    panel.click_beside("Pause on error");
    assert!(!panel.control().pause_on_error);
    assert!(panel.control().pause_when_done);
    panel.click_beside("Pause on error");
    assert!(panel.control().pause_on_error);

    // A switch follows a change from the app.
    let count_checked = |panel: &mut Panel| {
        let world = panel.app.world_mut();
        let mut checked = world.query_filtered::<(), With<Checked>>();
        checked.iter(world).count()
    };
    let before = count_checked(&mut panel);
    let mut control = panel.app.world_mut().resource_mut::<GenerationControl>();
    control.skip_void_cells = false;
    panel.wait();
    assert_eq!(count_checked(&mut panel), before - 1);
}

#[test]
fn a_model_of_the_list_becomes_the_brush() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    let hint = "Click a model or press Tab to select a cell.";
    assert!(panel.find(hint).is_some());
    assert!(panel.find("post").is_none());
    let next_cell = [
        (KeyCode::KeyX, Key::Character("x".into())),
        (KeyCode::ArrowRight, Key::ArrowRight),
    ];
    panel.press_keys(&next_cell);
    assert!(panel.find("2 possible models, 5 variations").is_some());

    panel.click("post");
    assert_eq!(panel.brush(), Some(("post".to_owned(), 0.0)));
    assert!(panel.has_around::<Selected>("post"));
    assert!(panel.find("post, 0°").is_some());
    let hint = "Hold X/Y/Z and click a cell to paint it.";
    assert!(panel.find(hint).is_some());
    let buttons = ["0°", "270°"].map(|name| panel.find(name).unwrap().0);
    let is_highlighted = |panel: &Panel, text: Entity| {
        let world = panel.app.world();
        let button = world.get::<ChildOf>(text).unwrap().parent();
        *world.get::<ButtonVariant>(button).unwrap() == ButtonVariant::Primary
    };
    assert_eq!(
        buttons.map(|text| is_highlighted(&panel, text)),
        [true, false]
    );
    panel.click("270°");
    assert_eq!(panel.brush(), Some(("post".to_owned(), 270.0)));
    // The buttons are still the same ones, so they do not flicker.
    assert_eq!(
        buttons.map(|text| is_highlighted(&panel, text)),
        [false, true]
    );

    panel.click(LONG_NAME);
    assert_eq!(panel.brush(), Some((LONG_NAME.to_owned(), 0.0)));
    assert!(!panel.has_around::<Selected>("post"));
    assert!(panel.find("270°").is_none(), "it has one rotation");

    panel.click("Clear");
    assert_eq!(panel.brush(), None);
}

#[test]
fn a_finished_grid_turns_the_list_off() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    panel.click("Run");
    assert_eq!(panel.cells_left(), 0);
    panel.press_keys(&[(KeyCode::Tab, Key::Tab)]);
    let hint = "Painting is off: every cell has its model.";
    assert!(panel.find(hint).is_some());
    let world = panel.app.world_mut();
    let mut texts = world.query::<&Text>();
    let names = ["post", LONG_NAME];
    let name = names.into_iter().find(|name| {
        let mut texts = texts.iter(world);
        texts.any(|text| text.0 == *name)
    });
    let name = name.unwrap();
    panel.click(name);
    assert_eq!(panel.brush(), None);
}

#[test]
fn a_long_name_ends_with_dots() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    assert!(panel.find("…").is_none());
    panel.press_keys(&[(KeyCode::Tab, Key::Tab)]);
    let (dots, size) = panel.find("…").unwrap();
    let (name, _) = panel.find(LONG_NAME).unwrap();
    let (name, dots) = (panel.center(name), panel.center(dots));
    assert_eq!(name.y, dots.y);
    let right = dots.x + size.x / 2.0;
    assert!(right < 1280.0, "{right}");
}

#[test]
fn a_shortened_name_is_whole_in_the_tooltip() {
    let mut panel = Panel::new(GenerationViewMode::StepByStepManual);
    panel.press_keys(&[(KeyCode::Tab, Key::Tab)]);
    panel.click(LONG_NAME);
    let editor = panel.app.world().resource::<EditorContext>();
    let model = editor.model_brush.as_ref().unwrap().instance;
    let world = panel.app.world_mut();
    let mut generators = world.query::<&mut Generator<Cartesian3D>>();
    let mut generator = generators.single_mut(world).unwrap();
    let cell = CellIndex::new(0);
    generator
        .set_and_propagate(cell, model, Persistence::EveryGeneration)
        .unwrap();
    panel.wait();

    // The cell and the brush show the same text. The name is also in the list.
    let whole_text = format!("{LONG_NAME}, 0°");
    assert_eq!(panel.find_all(&whole_text).len(), 2);
    let dots = panel.find_all("…");
    assert_eq!(dots.len(), 3);
    let mut tooltips = 0;
    for dots in dots {
        let position = panel.center(dots);
        panel.point(position, PointerAction::Move { delta: Vec2::ONE });
        // The tooltip appears after half a second.
        for _ in 0..30 {
            panel.app.update();
        }
        tooltips += panel.find_all(&whole_text).len() - 2;
    }
    assert_eq!(tooltips, 2);
}

#[test]
fn the_icons_load() {
    let mut panel = Panel::new(GenerationViewMode::StepByStepManual);
    let are_loaded = |panel: &mut Panel| {
        let world = panel.app.world_mut();
        let mut images = world.query::<&ImageNode>();
        let assets = world.resource::<AssetServer>();
        let mut images = images.iter(world);
        images.all(|node| assets.is_loaded(&node.image))
    };
    panel.wait_until(are_loaded);
    // The button has another icon now.
    panel.click("Run");
    assert!(panel.find("Pause").is_some());
    panel.wait_until(are_loaded);
}

#[test]
fn the_panel_can_disappear() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    let is_over = |panel: &mut Panel| {
        let system = is_pointer_over_tools_panel;
        panel.app.world_mut().run_system_cached(system).unwrap()
    };
    let world = panel.app.world_mut();
    let mut roots = world.query_filtered::<Entity, With<ToolsPanelRoot>>();
    let root = roots.single(world).unwrap();
    let center = panel.center(root);
    let move_mouse = PointerAction::Move { delta: Vec2::ONE };
    panel.point(center, move_mouse);
    panel.wait();
    assert!(is_over(&mut panel));
    panel.point(Vec2::new(100.0, 100.0), move_mouse);
    panel.wait();
    assert!(!is_over(&mut panel));

    panel.click_beside("Generation tools");
    let is_enabled = |panel: &Panel| panel.app.world().resource::<ToolsPanelConfig>().enabled;
    assert!(!is_enabled(&panel));
    assert!(panel.find("Generation tools").is_none());
    let f1 = [(KeyCode::F1, Key::F1)];
    panel.press_keys(&f1);
    assert!(is_enabled(&panel));
    assert!(panel.find("Generation tools").is_some());
}

#[test]
fn a_section_folds() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    assert!(panel.find("Show or hide panel").is_none());
    let (title, _) = panel.find("Keys").unwrap();
    let world = panel.app.world();
    let header = world.get::<ChildOf>(title).unwrap().parent();
    let toggle = world.get::<Children>(header).unwrap()[0];
    let position = panel.center(toggle);
    panel.click_at(position);
    assert!(panel.find("Show or hide panel").is_some());
    let position = panel.center(toggle);
    panel.click_at(position);
    assert!(panel.find("Show or hide panel").is_none());
}

#[test]
fn the_first_plugin_decides_whether_there_is_a_panel() {
    let view_mode = GenerationViewMode::Final;
    let mut app = new_app();
    app.add_plugins((
        debug_plugin_without_panel::<Cartesian3D>(view_mode),
        debug_plugin::<Cartesian2D>(view_mode),
    ));
    app.finish();
    app.cleanup();
    add_square_grid(&mut app);
    app.update();
    let world = app.world_mut();
    let mut panels = world.query_filtered::<(), With<ToolsPanelRoot>>();
    assert_eq!(panels.iter(world).count(), 0);

    let mut app = new_app();
    app.add_plugins((
        debug_plugin::<Cartesian3D>(view_mode),
        debug_plugin_without_panel::<Cartesian2D>(view_mode),
    ));
    let mut panel = Panel::start(app);
    let next_cell = [
        (KeyCode::KeyX, Key::Character("x".into())),
        (KeyCode::ArrowRight, Key::ArrowRight),
    ];
    panel.press_keys(&next_cell);
    panel.click("post");
    assert!(panel.find("0 of 12 cells").is_some());

    // The brush belongs to the rules of the first grid.
    let square_grid = add_square_grid(&mut panel.app);
    panel.press_keys(&[(KeyCode::Tab, Key::Tab)]);
    let active = panel.app.world().resource::<ActiveGeneration>().0;
    assert_eq!(active, Some(square_grid));
    assert!(panel.find("0 of 5 cells").is_some());
    assert!(panel.find("water").is_some());
    assert_eq!(panel.brush(), None);
    panel.click("Step");
    assert!(panel.find("1 of 5 cells").is_some());
    assert_eq!(panel.cells_left(), CELLS);
}

#[test]
fn a_hidden_panel_gives_the_keyboard_back() {
    let mut panel = Panel::new(GenerationViewMode::StepByStepManual);
    panel.click("Step by step, by hand");
    panel.press_keys(&[(KeyCode::F1, Key::F1)]);
    assert!(panel.find("Generation tools").is_none());
    panel.press_keys(&[(KeyCode::Space, Key::Space)]);
    assert!(panel.is_running());
}

#[test]
fn a_tooltip_stays_near_its_button() {
    for scale in [0.75, 1.0, 1.5] {
        let mut panel = Panel::new(GenerationViewMode::Final);
        panel.app.insert_resource(UiScale(scale));
        panel.wait();
        let (button, _) = panel.find("Restart").unwrap();
        // The pointer uses the pixels of the window.
        let position = panel.center(button);
        panel.point(position * scale, PointerAction::Move { delta: Vec2::ONE });
        // The tooltip appears after half a second.
        for _ in 0..30 {
            panel.app.update();
        }
        let (tooltip, _) = panel
            .find("Start again, and keep the painted cells")
            .unwrap();
        let distance = (panel.center(tooltip) - position).abs();
        assert!(distance.x < 120.0, "{scale}: {distance}");
        assert!((20.0..40.0).contains(&distance.y), "{scale}: {distance}");
    }
}

#[test]
fn the_menu_shows_the_mode_that_the_app_chooses_at_startup() {
    let interval = Duration::from_secs(1);
    let view_mode = GenerationViewMode::StepByStepTimed {
        steps_count: 3,
        interval,
    };
    let mut app = new_app();
    app.add_plugins(debug_plugin::<Cartesian3D>(GenerationViewMode::Final))
        .add_systems(
            PostStartup,
            move |mut current: ResMut<GenerationViewMode>| {
                *current = view_mode;
            },
        );
    let mut panel = Panel::start(app);
    assert!(panel.find("Step by step, timed").is_some());
    assert!(panel.find("Whole grid at once").is_none());
    assert_eq!(panel.view_mode(), view_mode, "the menu changes nothing");
}

#[test]
fn a_tooltip_is_on_the_camera_of_the_panel() {
    let mut panel = Panel::new(GenerationViewMode::Final);
    let world = panel.app.world_mut();
    let order = 1;
    let camera = (
        Camera2d,
        Camera {
            order,
            ..Default::default()
        },
    );
    world.spawn(camera);
    let mut cameras = world.query::<(Entity, &Camera)>();
    let (camera, _) = cameras
        .iter(world)
        .find(|(_, camera)| camera.order == 0)
        .unwrap();
    let mut roots = world.query_filtered::<Entity, With<ToolsPanelRoot>>();
    let root = roots.single(world).unwrap();
    world.entity_mut(root).insert(UiTargetCamera(camera));
    panel.wait();
    let (button, _) = panel.find("Restart").unwrap();
    let position = panel.center(button);
    panel.point(position, PointerAction::Move { delta: Vec2::ONE });
    for _ in 0..30 {
        panel.app.update();
    }
    let (tooltip, _) = panel
        .find("Start again, and keep the painted cells")
        .unwrap();
    let target = panel.app.world().get::<ComputedUiTargetCamera>(tooltip);
    assert_eq!(target.unwrap().get(), Some(camera));
}

#[test]
fn a_failure_on_the_last_cell_is_a_failure() {
    // Each cell of a loop of 3 cells has to differ from its neighbours, with only two models.
    let mut sockets = SocketCollection::new();
    let (black, white, any) = (sockets.create(), sockets.create(), sockets.create());
    sockets.add_connections([(black, [white]), (any, [any])]);
    let mut models = ModelCollection::new();
    for side in [black, white] {
        models.create(SocketsCartesian2D::Simple {
            x_pos: side,
            x_neg: side,
            y_pos: any,
            y_neg: any,
        });
    }
    let grid = RegularGrid::new_cartesian_2d(3, 1).looping_x();
    let rules = RulesBuilder::new_cartesian_2d(models, sockets);
    let mut builder = GeneratorBuilder::new()
        .with_rules(rules.build().unwrap())
        .with_grid(grid.clone());
    let observer = builder.add_queued_observer();
    let generator = builder.build().unwrap();

    let view_mode = GenerationViewMode::StepByStepManual;
    let mut app = new_app();
    app.add_plugins((
        debug_plugin::<Cartesian3D>(view_mode),
        debug_plugin::<Cartesian2D>(view_mode),
    ));
    let mut panel = Panel::start(app);
    let world = panel.app.world_mut();
    let entity = world.spawn((grid, generator, observer)).id();
    world.insert_resource(ActiveGeneration(Some(entity)));
    panel.wait();
    panel.click("Step");
    assert!(panel.find("Failed").is_some());
    assert!(panel.find("Done").is_none());
    assert!(panel
        .find("Painting is off: the generation failed.")
        .is_some());
    assert!(!panel.has_around::<InteractionDisabled>("Step"));

    // The next step starts again.
    panel.click("Step");
    assert!(panel.find("Paused").is_some());
    assert!(panel.find("0 of 3 cells").is_some());
}
