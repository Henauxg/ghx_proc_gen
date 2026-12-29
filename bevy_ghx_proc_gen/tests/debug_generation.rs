//! The debug plugin without a window: how it runs the generators, and what it reports.
#![cfg(test)]
#![cfg(feature = "debug-plugin")]

use std::mem;
use std::time::Duration;

use bevy::app::App;
use bevy::asset::Assets;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::Messages;
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::ResMut;
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::MouseButton;
use bevy::input::ButtonInput;
use bevy::mesh::Mesh;
#[cfg(feature = "picking")]
use bevy::pbr::StandardMaterial;
use bevy::text::{TextIterScratch, TextSpan};
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::markers::{GridMarker, MarkerDespawnEvent};
use bevy_ghx_proc_gen::debug_plugin::generation::{
    ActiveGeneration, ErrorMarkers, GenerationControl, GenerationControlStatus, GenerationViewMode,
};
use bevy_ghx_proc_gen::debug_plugin::{CursorUiMode, DebugPluginConfig, ProcGenDebugRunnerPlugin};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::ModelCollection;
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{
    Socket, SocketCollection, SocketsCartesian2D,
};
use bevy_ghx_proc_gen::proc_gen::generator::{Generator, RngMode};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::Cartesian2D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::Hex2D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::{CellsGeneratedEvent, GenerationResetEvent};

type SquareGenerator = Generator<Cartesian2D, RegularGrid<Cartesian2D>>;

const FRAME: Duration = Duration::from_millis(100);

/// An event of the plugin.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Reset(Entity),
    /// The number of cells that got their model.
    Cells(Entity, usize),
}

#[derive(Resource, Default)]
struct Events(Vec<Event>);

fn new_app(generation_view_mode: GenerationViewMode) -> App {
    new_app_with(DebugPluginConfig {
        generation_view_mode,
        cursor_ui_mode: CursorUiMode::None,
    })
}

fn new_app_with(config: DebugPluginConfig) -> App {
    let mut app = App::new();
    app.add_plugins((
        TimePlugin,
        ProcGenDebugRunnerPlugin::<Cartesian2D> {
            config,
            ..Default::default()
        },
        // The plugins of two coordinate systems share the timer and the settings.
        ProcGenDebugRunnerPlugin::<Hex2D> {
            config,
            ..Default::default()
        },
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<Assets<Mesh>>()
    .init_resource::<TextIterScratch>()
    .init_resource::<Events>()
    .add_message::<MarkerDespawnEvent>()
    .add_observer(
        |reset: On<GenerationResetEvent>, mut events: ResMut<Events>| {
            events.0.push(Event::Reset(reset.event().0));
        },
    )
    .add_observer(
        |generated: On<CellsGeneratedEvent>, mut events: ResMut<Events>| {
            let CellsGeneratedEvent { entity, cells } = generated.event();
            events.0.push(Event::Cells(*entity, cells.len()));
        },
    );
    #[cfg(feature = "picking")]
    app.init_resource::<Assets<StandardMaterial>>();
    app.update();
    app
}

/// Spawns a generator with two models. `connect` connects the socket of the first one and the
/// socket of the second one.
fn add_generator(
    app: &mut App,
    grid: RegularGrid<Cartesian2D>,
    connect: impl FnOnce(&mut SocketCollection, Socket, Socket),
) -> Entity {
    let mut sockets = SocketCollection::new();
    let (first, second) = (sockets.create(), sockets.create());
    connect(&mut sockets, first, second);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(first));
    models.create(SocketsCartesian2D::Mono(second));
    let rules = RulesBuilder::new_cartesian_2d(models, sockets);
    let mut builder = GeneratorBuilder::new()
        .with_rules(rules.build().unwrap())
        .with_grid(grid.clone())
        .with_rng(RngMode::Seeded(1));
    let observer = builder.add_queued_observer();
    let generator = builder.build().unwrap();
    app.world_mut().spawn((grid, generator, observer)).id()
}

/// Spawns a grid of 9 cells, on which each model fits everywhere.
fn add_free_generator(app: &mut App) -> Entity {
    let grid = RegularGrid::new_cartesian_2d(3, 3);
    add_generator(app, grid, |sockets, first, second| {
        sockets.add_connection(first, [first, second]);
        sockets.add_connection(second, [first, second]);
    })
}

/// Spawns a ring of 3 cells whose neighbours need different models. The generation always fails,
/// because there are only 2 models.
fn add_impossible_generator(app: &mut App) -> Entity {
    let grid = RegularGrid::new_cartesian_2d(3, 1).looping_x();
    add_generator(app, grid, |sockets, first, second| {
        sockets.add_connection(first, [second]);
    })
}

fn control(app: &mut App) -> &mut GenerationControl {
    app.world_mut()
        .resource_mut::<GenerationControl>()
        .into_inner()
}

/// Continues the generation for one frame, and returns the events of this frame.
fn run_frame(app: &mut App) -> Vec<Event> {
    control(app).status = GenerationControlStatus::Ongoing;
    app.update();
    mem::take(&mut app.world_mut().resource_mut::<Events>().0)
}

fn is_paused(app: &mut App) -> bool {
    control(app).status == GenerationControlStatus::Paused
}

fn cells_left(app: &App, entity: Entity) -> usize {
    let generator = app.world().get::<SquareGenerator>(entity).unwrap();
    generator.cells_left()
}

#[test]
fn the_panel_is_empty_without_a_cursor() {
    let mut app = new_app_with(DebugPluginConfig {
        generation_view_mode: GenerationViewMode::Final,
        cursor_ui_mode: CursorUiMode::Panel,
    });
    app.update();
    let world = app.world_mut();
    let mut sections = world.query::<&TextSpan>();
    let texts: Vec<&str> = sections.iter(world).map(|text| text.0.as_str()).collect();
    assert_eq!(texts, ["", ""]);
}

#[test]
fn a_whole_grid_is_generated_and_then_starts_again() {
    let mut app = new_app(GenerationViewMode::Final);
    let entity = add_free_generator(&mut app);
    app.update();
    assert_eq!(cells_left(&app, entity), 9, "it is paused at first");

    assert_eq!(run_frame(&mut app), [Event::Cells(entity, 9)]);
    assert!(is_paused(&mut app));
    // The first frame empties the grid, and the second one fills it.
    assert_eq!(run_frame(&mut app), [Event::Reset(entity)]);
    assert!(is_paused(&mut app));
    assert_eq!(cells_left(&app, entity), 9);
    assert_eq!(run_frame(&mut app), [Event::Cells(entity, 9)]);

    let control = control(&mut app);
    control.pause_on_reinitialize = false;
    control.pause_when_done = false;
    let expected = [Event::Reset(entity), Event::Cells(entity, 9)];
    assert_eq!(run_frame(&mut app), expected);
    assert!(!is_paused(&mut app));
}

#[test]
fn a_finished_grid_does_not_restart_the_others() {
    let mut app = new_app(GenerationViewMode::Final);
    let [first, second] = [(); 2].map(|()| add_free_generator(&mut app));
    let mut run_on = |entity| {
        app.insert_resource(ActiveGeneration(Some(entity)));
        run_frame(&mut app)
    };
    assert_eq!(run_on(first), [Event::Cells(first, 9)]);
    assert_eq!(run_on(second), [Event::Cells(second, 9)]);
    assert_eq!(run_on(first), [Event::Reset(first)]);
    assert_eq!(run_on(second), [Event::Reset(second)]);
}

#[test]
fn the_timed_mode_waits_between_its_steps() {
    let mut app = new_app(GenerationViewMode::StepByStepTimed {
        steps_count: 2,
        interval: 3 * FRAME,
    });
    let entity = add_free_generator(&mut app);
    // The generator is chosen in this frame.
    app.update();
    control(&mut app).status = GenerationControlStatus::Ongoing;
    let mut run_until_next_steps = || {
        let before = cells_left(&app, entity);
        let mut frames = 0;
        while cells_left(&app, entity) == before && frames < 10 {
            app.update();
            frames += 1;
        }
        (frames, cells_left(&app, entity))
    };
    // The time to the first steps depends on the order of the systems in the first frame.
    assert_eq!(run_until_next_steps().1, 7);
    assert_eq!(run_until_next_steps(), (3, 5));
    assert_eq!(run_until_next_steps(), (3, 3));

    control(&mut app).status = GenerationControlStatus::Paused;
    for _ in 0..6 {
        app.update();
    }
    assert_eq!(cells_left(&app, entity), 3);
}

#[test]
fn a_failed_cell_has_a_marker_until_the_generation_starts_again() {
    let mut app = new_app(GenerationViewMode::StepByStepManual);
    let entity = add_impossible_generator(&mut app);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(KeyCode::ArrowUp);

    assert!(!run_frame(&mut app).contains(&Event::Reset(entity)));
    assert!(is_paused(&mut app));
    let markers = app.world().get::<ErrorMarkers>(entity).unwrap().0.clone();
    let [marker] = markers[..] else {
        panic!("there are {} markers", markers.len());
    };
    assert!(app.world().get::<GridMarker>(marker).is_some());
    let parent = app.world().get::<ChildOf>(marker).unwrap().parent();
    assert_eq!(parent, entity);

    assert_eq!(run_frame(&mut app), [Event::Reset(entity)]);
    assert!(is_paused(&mut app));
    let markers = app.world().get::<ErrorMarkers>(entity).unwrap();
    assert_eq!(markers.0, []);
    let mut messages = app
        .world_mut()
        .resource_mut::<Messages<MarkerDespawnEvent>>();
    let removed: Vec<MarkerDespawnEvent> = messages.drain().collect();
    assert_eq!(removed, [MarkerDespawnEvent::Marker(marker)]);

    control(&mut app).pause_on_error = false;
    run_frame(&mut app);
    assert!(!is_paused(&mut app));
}
