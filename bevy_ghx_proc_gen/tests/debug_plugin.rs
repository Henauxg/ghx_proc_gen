//! The debug plugin without a window: the keyboard, the cells to point at and the brush.
#![cfg(test)]
#![cfg(all(feature = "debug-plugin", feature = "tools-panel"))]

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use bevy::app::{App, Plugins, PostUpdate, PreUpdate};
use bevy::asset::{Assets, Handle};
use bevy::camera::{Camera, ComputedCameraValues, RenderTargetInfo};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Query, ResMut};
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::MouseButton;
use bevy::input::touch::{self, TouchInput, TouchPhase, Touches};
use bevy::input::ButtonInput;
use bevy::math::{Mat4, UVec2, Vec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d, VertexAttributeValues};
use bevy::pbr::StandardMaterial;
use bevy::sprite::Sprite;
use bevy::text::{TextIterScratch, TextSpan};
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use bevy::transform::components::Transform;
use bevy::transform::{TransformPlugin, TransformSystems};
use bevy::ui::widget::Text;
use bevy::ui::UiSystems;
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::markers::{self, GridMarker};
use bevy_ghx_proc_gen::bevy_ghx_grid::debug_plugin::view::{
    DebugGridView, DebugGridView2dBundle, DebugGridView3dBundle,
};
use bevy_ghx_proc_gen::debug_plugin::cursor::{
    Cursor, CursorInfo, CursorKeyboardMovementSettings, CursorOverlay, CursorsPanelText,
    SelectCursor,
};
use bevy_ghx_proc_gen::debug_plugin::editor::{self, EditorContext, ModelBrush};
use bevy_ghx_proc_gen::debug_plugin::generation::{
    ActiveGeneration, GenerationControl, GenerationControlStatus, GenerationViewMode,
};
use bevy_ghx_proc_gen::debug_plugin::picking::{
    CellOutMessage, CellOverMessage, CellSelectedMessage, OverCursor,
};
use bevy_ghx_proc_gen::debug_plugin::{CursorUiMode, DebugPluginConfig, ProcGenDebugRunnerPlugin};
use bevy_ghx_proc_gen::proc_gen::generator::builder::GeneratorBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::model::{ModelCollection, ModelIndex, ModelInstance};
use bevy_ghx_proc_gen::proc_gen::generator::rules::RulesBuilder;
use bevy_ghx_proc_gen::proc_gen::generator::socket::{
    SocketCollection, SocketsCartesian2D, SocketsCartesian3D, SocketsHex2D, SocketsHex3D,
};
use bevy_ghx_proc_gen::proc_gen::generator::{Generator, RngMode};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::cartesian::coordinates::{Cartesian2D, Cartesian3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::grid::CellIndex;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::{Hex2D, Hex3D};
use bevy_ghx_proc_gen::proc_gen::ghx_grid::layout::GridLayout;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::position::CellPosition;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;
use bevy_ghx_proc_gen::{
    CellsGeneratedEvent, CursorTarget, GenerationResetEvent, GridCell, VoidCells,
};

const CELL_SIZE: Vec3 = Vec3::new(2.0, 1.0, 2.0);
const FRAME: Duration = Duration::from_millis(100);

fn debug_plugin<C: CoordinateSystem>(
    generation_view_mode: GenerationViewMode,
) -> ProcGenDebugRunnerPlugin<C> {
    ProcGenDebugRunnerPlugin {
        config: DebugPluginConfig {
            generation_view_mode,
            cursor_ui_mode: CursorUiMode::None,
            has_tools_panel: false,
        },
        ..Default::default()
    }
}

fn new_app<C: CoordinateSystem>(generation_view_mode: GenerationViewMode) -> App {
    new_app_with(debug_plugin::<C>(generation_view_mode))
}

/// The texts of the user interface when Bevy prepares their layout. A text that changes later only
/// appears in the next frame.
#[derive(Resource, Default)]
struct TextsForLayout(HashMap<Entity, String>);

fn read_texts(
    mut texts: ResMut<TextsForLayout>,
    roots: Query<(Entity, &Text, Option<&Children>)>,
    spans: Query<&TextSpan>,
) {
    texts.0.clear();
    for (entity, text, children) in &roots {
        let mut full_text = text.0.clone();
        for span in spans.iter_many(children.into_iter().flatten()) {
            full_text.push_str(&span.unwrap().0);
        }
        texts.0.insert(entity, full_text);
    }
}

fn new_app_with<M>(debug_plugins: impl Plugins<M>) -> App {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    let mut app = App::new();
    // Without an explicit order, Bevy tends to run first what it gets first.
    app.init_resource::<TextsForLayout>()
        .add_systems(PostUpdate, read_texts.in_set(UiSystems::Content))
        .add_plugins((TimePlugin, debug_plugins))
        .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Touches>()
        .add_message::<TouchInput>()
        .add_systems(PreUpdate, touch::touch_screen_input_system)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<TextIterScratch>();
    app.update();
    app
}

/// Creates two models that fit everywhere.
fn hex_3d_generator(grid: &RegularGrid<Hex3D>) -> Generator<Hex3D> {
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::new();
    models
        .create(SocketsHex3D::Mono(socket))
        .with_all_rotations();
    models.create(SocketsHex3D::Mono(socket));
    GeneratorBuilder::new()
        .with_rules(RulesBuilder::new_hex_3d(models, sockets).build().unwrap())
        .with_grid(grid.clone())
        .with_rng(RngMode::Seeded(1))
        .build()
        .unwrap()
}

fn add_hex_3d(app: &mut App, grid: &RegularGrid<Hex3D>) -> Entity {
    let view = DebugGridView3dBundle {
        view: DebugGridView::new(Color::WHITE, CELL_SIZE),
        ..Default::default()
    };
    let entity = (grid.clone(), hex_3d_generator(grid), view);
    app.world_mut().spawn(entity).id()
}

fn add_square_2d(app: &mut App, grid: &RegularGrid<Cartesian2D>) -> Entity {
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(socket));
    let rules = RulesBuilder::new_cartesian_2d(models, sockets);
    let generator = GeneratorBuilder::new()
        .with_rules(rules.build().unwrap())
        .with_grid(grid.clone())
        .build()
        .unwrap();
    let view = DebugGridView2dBundle::default();
    let entity = (grid.clone(), generator, view);
    app.world_mut().spawn(entity).id()
}

/// Runs a frame in which the user presses `new_keys`, while `held_keys` were already pressed.
fn frame(app: &mut App, held_keys: &[KeyCode], new_keys: &[KeyCode]) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    for &key in held_keys {
        keys.press(key);
        keys.clear_just_pressed(key);
    }
    for &key in new_keys {
        keys.press(key);
    }
    app.update();
}

fn selected(app: &mut App) -> Option<(Entity, CellPosition)> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&Cursor, With<SelectCursor>>();
    let cell = query.single(world).unwrap().0?;
    assert!(world.get::<GridMarker>(cell.marker).is_some());
    Some((cell.grid, cell.position))
}

fn targets(app: &mut App) -> Vec<(Entity, CellIndex)> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(Entity, &GridCell), With<CursorTarget>>();
    let cells = query.iter(world).map(|(entity, cell)| (entity, cell.0));
    cells.collect()
}

fn target_cells(app: &mut App) -> Vec<usize> {
    let mut cells: Vec<usize> = targets(app).iter().map(|(_, cell)| cell.get()).collect();
    cells.sort_unstable();
    cells
}

fn target_on(app: &mut App, index: usize) -> Entity {
    let mut targets = targets(app).into_iter();
    targets.find(|(_, cell)| cell.get() == index).unwrap().0
}

#[test]
fn the_keyboard_moves_the_selection_along_each_axis() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_3d(3, 2, 4);
    let entity = add_hex_3d(&mut app, &grid);
    assert_eq!(selected(&mut app), None);

    let (next, previous) = (KeyCode::ArrowRight, KeyCode::ArrowLeft);
    let moves = [
        // The first key selects the first cell.
        (KeyCode::KeyX, next, (0, 0, 0)),
        (KeyCode::KeyX, next, (1, 0, 0)),
        (KeyCode::KeyZ, next, (1, 0, 1)),
        (KeyCode::KeyZ, next, (1, 0, 2)),
        (KeyCode::KeyY, next, (1, 1, 2)),
        // There is no third layer.
        (KeyCode::KeyY, next, (1, 1, 2)),
        (KeyCode::KeyX, previous, (0, 1, 2)),
        (KeyCode::KeyX, previous, (0, 1, 2)),
        (KeyCode::KeyZ, previous, (0, 1, 1)),
    ];
    for (axis, key, expected) in moves {
        frame(&mut app, &[axis], &[key]);
        assert_eq!(selected(&mut app), Some((entity, expected.into())));
        frame(&mut app, &[], &[]);
    }

    frame(&mut app, &[], &[KeyCode::Escape]);
    assert_eq!(selected(&mut app), None);
}

#[test]
fn a_cursor_that_moves_removes_its_marker() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    add_hex_3d(&mut app, &RegularGrid::new_hex_3d(2, 1, 2));
    let marker = |app: &mut App| {
        let world = app.world_mut();
        let mut query = world.query_filtered::<&Cursor, With<SelectCursor>>();
        query.single(world).unwrap().0.unwrap().marker
    };
    let exists = |app: &App, marker: Entity| app.world().get_entity(marker).is_ok();

    frame(&mut app, &[KeyCode::KeyX], &[KeyCode::ArrowRight]);
    let first = marker(&mut app);
    assert!(exists(&app, first));
    frame(&mut app, &[KeyCode::KeyX], &[KeyCode::ArrowRight]);
    assert!(!exists(&app, first));
    let second = marker(&mut app);
    assert!(exists(&app, second));
    frame(&mut app, &[], &[KeyCode::Escape]);
    assert!(!exists(&app, second));
}

#[test]
fn a_key_that_stays_pressed_moves_faster_after_a_while() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    app.insert_resource(CursorKeyboardMovementSettings {
        default_cooldown: 2 * FRAME,
        short_cooldown: FRAME,
        speed_up_delay: Duration::from_millis(500),
    });
    let entity = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(20, 1, 1));
    let axis = KeyCode::KeyX;
    let key = KeyCode::ArrowRight;
    frame(&mut app, &[axis], &[key]);
    let mut columns = Vec::new();
    for _ in 0..8 {
        frame(&mut app, &[axis, key], &[]);
        let (grid, position) = selected(&mut app).unwrap();
        assert_eq!(grid, entity);
        columns.push(position.x);
    }
    // A frame is 100 ms long.
    assert_eq!(columns, [0, 1, 1, 2, 2, 3, 4, 5]);
}

#[test]
fn tab_goes_through_the_grids() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let tab = |app: &mut App| {
        frame(app, &[], &[KeyCode::Tab]);
        let active = app.world().resource::<ActiveGeneration>().0;
        let selected = selected(app);
        assert_eq!(selected.map(|cell| cell.0), active);
        selected
    };
    // Nothing happens without a generator.
    assert_eq!(tab(&mut app), None);

    let grid = RegularGrid::new_hex_3d(2, 1, 2);
    let all = [(); 3].map(|()| add_hex_3d(&mut app, &grid));
    let chosen: Vec<Entity> = (0..6).map(|_| tab(&mut app).unwrap().0).collect();
    let (first_round, second_round) = chosen.split_at(3);
    assert_eq!(first_round, second_round);
    assert_eq!(
        BTreeSet::from_iter(first_round.iter().copied()),
        BTreeSet::from(all)
    );
}

#[test]
fn square_and_hex_grids_share_the_keyboard_and_the_selection() {
    let view_mode = GenerationViewMode::Final;
    let mut app = new_app_with((
        debug_plugin::<Hex3D>(view_mode),
        debug_plugin::<Cartesian2D>(view_mode),
    ));
    let hex = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(3, 1, 3));
    let square = add_square_2d(&mut app, &RegularGrid::new_cartesian_2d(4, 4));

    frame(&mut app, &[], &[KeyCode::Space]);
    let status = app.world().resource::<GenerationControl>().status;
    assert_eq!(status, GenerationControlStatus::Ongoing);

    let mut chosen = Vec::new();
    for _ in 0..4 {
        frame(&mut app, &[], &[KeyCode::Tab]);
        let (grid, position) = selected(&mut app).unwrap();
        assert_eq!(position, CellPosition::default());
        chosen.push(grid);

        // The selection moves by one cell, and all the targets are on its grid.
        frame(&mut app, &[KeyCode::KeyX], &[KeyCode::ArrowRight]);
        let position = CellPosition::new(1, 0, 0);
        assert_eq!(selected(&mut app), Some((grid, position)));
        let targets = targets(&mut app);
        let count = if grid == hex { 5 } else { 7 };
        assert_eq!(targets.len(), count);
        for (target, _) in targets {
            let parent = app.world().get::<ChildOf>(target).unwrap().parent();
            assert_eq!(parent, grid);
        }
    }
    assert!(chosen == [hex, square, hex, square] || chosen == [square, hex, square, hex]);
}

#[test]
fn a_despawned_grid_loses_the_selection() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_3d(2, 1, 2);
    let all = [(); 2].map(|()| add_hex_3d(&mut app, &grid));
    frame(&mut app, &[], &[KeyCode::Tab]);
    let (chosen, _) = selected(&mut app).unwrap();
    let active = |app: &App| app.world().resource::<ActiveGeneration>().0;
    assert_eq!(active(&app), Some(chosen));

    app.world_mut().entity_mut(chosen).despawn();
    frame(&mut app, &[], &[]);
    let world = app.world_mut();
    let mut query = world.query_filtered::<&Cursor, With<SelectCursor>>();
    assert!(query.single(world).unwrap().0.is_none());
    let other = all.into_iter().find(|&entity| entity != chosen).unwrap();
    assert_eq!(active(&app), Some(other));

    app.world_mut().entity_mut(other).despawn();
    app.update();
    assert_eq!(active(&app), None);
}

#[test]
fn a_removed_generator_makes_room_for_the_next_one() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_3d(2, 1, 2);
    let first = add_hex_3d(&mut app, &grid);
    frame(&mut app, &[], &[KeyCode::Tab]);
    let active = |app: &App| app.world().resource::<ActiveGeneration>().0;

    // A generator that is replaced keeps its selection.
    let mut entity = app.world_mut().entity_mut(first);
    entity.remove::<Generator<Hex3D>>();
    entity.insert(hex_3d_generator(&grid));
    frame(&mut app, &[], &[]);
    assert_eq!(active(&app), Some(first));
    assert!(selected(&mut app).is_some());

    let second = add_hex_3d(&mut app, &grid);
    let mut entity = app.world_mut().entity_mut(first);
    entity.remove::<(Generator<Hex3D>, RegularGrid<Hex3D>)>();
    frame(&mut app, &[], &[]);
    assert_eq!(active(&app), Some(second));
    assert_eq!(selected(&mut app), None);

    // A generator without a grid is not chosen.
    let mut entity = app.world_mut().entity_mut(second);
    entity.remove::<RegularGrid<Hex3D>>();
    frame(&mut app, &[], &[]);
    assert_eq!(active(&app), None);
}

#[test]
fn tab_skips_an_entity_that_lost_its_generator_or_its_grid() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_3d(2, 1, 2);
    let [complete, no_generator, no_grid] = [(); 3].map(|()| add_hex_3d(&mut app, &grid));
    app.update();
    let world = app.world_mut();
    world.entity_mut(no_generator).remove::<Generator<Hex3D>>();
    world.entity_mut(no_grid).remove::<RegularGrid<Hex3D>>();
    for _ in 0..3 {
        frame(&mut app, &[], &[KeyCode::Tab]);
        assert_eq!(selected(&mut app).map(|cell| cell.0), Some(complete));
    }
}

#[test]
fn without_a_selection_the_keyboard_selects_a_cell_of_the_active_grid() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_3d(2, 1, 2);
    let all = [(); 3].map(|()| add_hex_3d(&mut app, &grid));
    for active in all {
        frame(&mut app, &[], &[KeyCode::Escape]);
        app.insert_resource(ActiveGeneration(Some(active)));
        frame(&mut app, &[KeyCode::KeyX], &[KeyCode::ArrowRight]);
        let first_cell = CellPosition::default();
        assert_eq!(selected(&mut app), Some((active, first_cell)));
        assert_eq!(app.world().resource::<ActiveGeneration>().0, Some(active));
    }
}

/// Returns a camera above the grid, with the values that a window would give it.
fn camera_above() -> (Camera, Transform) {
    let computed = ComputedCameraValues {
        // It shows 40 units in each direction, without perspective.
        clip_from_view: Mat4::from_scale(Vec3::new(0.05, 0.05, -0.05)),
        target_info: Some(RenderTargetInfo {
            physical_size: UVec2::splat(400),
            scale_factor: 1.0,
        }),
        ..Default::default()
    };
    let camera = Camera {
        computed,
        ..Default::default()
    };
    let transform = Transform::from_xyz(0.0, 10.0, 0.0).looking_at(Vec3::ZERO, Vec3::Z);
    (camera, transform)
}

#[test]
fn the_overlays_follow_their_cursors_in_the_same_frame() {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    fn overlay_of<T: Component>(app: &mut App) -> String {
        let world = app.world_mut();
        let mut cursors = world.query_filtered::<Entity, With<T>>();
        let cursor = cursors.single(world).unwrap();
        let mut overlays = world.query::<(Entity, &CursorOverlay)>();
        let mut overlays = overlays.iter(world);
        let (entity, _) = overlays
            .find(|(_, overlay)| overlay.cursor_entity == cursor)
            .unwrap();
        let texts = &world.resource::<TextsForLayout>().0;
        texts.get(&entity).cloned().unwrap_or_default()
    }

    let mut app = new_app_with(ProcGenDebugRunnerPlugin::<Hex3D> {
        config: DebugPluginConfig {
            generation_view_mode: GenerationViewMode::Final,
            cursor_ui_mode: CursorUiMode::Overlay,
            has_tools_panel: false,
        },
        ..Default::default()
    });
    app.add_plugins(TransformPlugin).add_systems(
        PostUpdate,
        markers::insert_transform_on_new_markers::<Hex3D>.before(TransformSystems::Propagate),
    );
    app.world_mut().spawn(camera_above());
    let grid = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(3, 1, 3));
    app.world_mut()
        .entity_mut(grid)
        .insert(Transform::default());

    // This selects the first cell, which the targets need.
    frame(&mut app, &[], &[KeyCode::Tab]);
    for index in 1..9 {
        // Each change of the selected cell replaces the targets.
        frame(&mut app, &[KeyCode::KeyY], &[]);
        let target = target_on(&mut app, index);
        app.world_mut().write_message(CellOverMessage(target));
        app.world_mut().write_message(CellSelectedMessage(target));
        frame(&mut app, &[KeyCode::KeyY], &[]);
        for text in [
            overlay_of::<OverCursor>(&mut app),
            overlay_of::<SelectCursor>(&mut app),
        ] {
            let has_cell = text.contains(&format!("index: {index}}}"));
            // This is what the text says before it gets the information of the generator.
            let has_information = !text.contains("No models possible");
            assert!(has_cell && has_information, "cell {index}: {text:?}");
        }
    }

    // The camera now points away from the grid.
    let world = app.world_mut();
    let mut cameras = world.query_filtered::<&mut Transform, With<Camera>>();
    let mut camera = cameras.single_mut(world).unwrap();
    camera.look_to(Vec3::Y, Vec3::Z);
    frame(&mut app, &[KeyCode::KeyY], &[]);
    assert_eq!(overlay_of::<SelectCursor>(&mut app), "");

    let world = app.world_mut();
    let mut camera = world.query_filtered::<&mut Transform, With<Camera>>();
    let mut camera = camera.single_mut(world).unwrap();
    *camera = camera_above().1;
    frame(&mut app, &[KeyCode::KeyY], &[]);
    assert_ne!(overlay_of::<SelectCursor>(&mut app), "");
    // With two cameras, the plugin does not know which one to use.
    app.world_mut().spawn(camera_above());
    frame(&mut app, &[KeyCode::KeyY], &[]);
    assert_eq!(overlay_of::<SelectCursor>(&mut app), "");
}

#[test]
fn the_panel_shows_the_selected_cell_and_the_cell_under_the_mouse() {
    let mut app = new_app_with(ProcGenDebugRunnerPlugin::<Hex3D> {
        config: DebugPluginConfig {
            generation_view_mode: GenerationViewMode::Final,
            cursor_ui_mode: CursorUiMode::Panel,
            has_tools_panel: false,
        },
        ..Default::default()
    });
    let entity = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(2, 1, 2));
    let lines = |app: &mut App| {
        let world = app.world_mut();
        let mut panels = world.query_filtered::<Entity, With<CursorsPanelText>>();
        let panel = panels.single(world).unwrap();
        let text = &world.resource::<TextsForLayout>().0[&panel];
        text.lines().map(str::to_owned).collect::<Vec<String>>()
    };
    assert_eq!(lines(&mut app), [""; 0]);

    frame(&mut app, &[], &[KeyCode::Tab]);
    let selected_lines = lines(&mut app);
    assert_eq!(selected_lines[0], "Selected:");
    assert!(!selected_lines.iter().any(|line| line.contains("N/A")));

    frame(&mut app, &[KeyCode::KeyX], &[]);
    let target = target_on(&mut app, 1);
    app.world_mut().write_message(CellOverMessage(target));
    frame(&mut app, &[KeyCode::KeyX], &[]);
    let both = lines(&mut app);
    assert_eq!(both[0], "Hovered:");
    assert!(both.ends_with(&selected_lines), "{both:?}");

    // The information disappears when the mouse leaves the cell, or when the grid starts again.
    app.world_mut().write_message(CellOutMessage(target));
    frame(&mut app, &[KeyCode::KeyX], &[]);
    assert_eq!(lines(&mut app), selected_lines);
    app.world_mut().write_message(CellOverMessage(target));
    frame(&mut app, &[KeyCode::KeyX], &[]);
    assert_eq!(lines(&mut app), both);
    app.world_mut().trigger(GenerationResetEvent(entity));
    frame(&mut app, &[KeyCode::KeyX], &[]);
    assert_eq!(lines(&mut app), selected_lines);
}

#[test]
fn a_cursor_knows_the_models_of_its_cell() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let entity = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(2, 1, 2));
    let info = |app: &mut App| {
        let world = app.world_mut();
        let mut query = world.query_filtered::<&CursorInfo, With<SelectCursor>>();
        let info = query.single(world).unwrap();
        (info.models_variations.len(), info.total_models_count)
    };
    assert_eq!(info(&mut app), (0, 0));
    frame(&mut app, &[], &[KeyCode::Tab]);
    // The first model has 6 rotations.
    assert_eq!(info(&mut app), (2, 7));

    let generator = |app: &mut App, run: fn(&mut Generator<Hex3D>)| {
        let world = app.world_mut();
        run(&mut world.get_mut::<Generator<Hex3D>>(entity).unwrap());
    };
    generator(&mut app, |generator| {
        generator.generate_grid().unwrap();
    });
    let cells = Vec::new();
    app.world_mut()
        .trigger(CellsGeneratedEvent { entity, cells });
    assert_eq!(info(&mut app), (1, 1));

    generator(&mut app, |generator| {
        generator.reinitialize();
    });
    app.world_mut().trigger(GenerationResetEvent(entity));
    assert_eq!(info(&mut app), (2, 7));
}

#[test]
fn the_3d_targets_are_a_line_and_the_plane_across_it() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_3d(4, 3, 5);
    let entity = add_hex_3d(&mut app, &grid);
    for (axis, times) in [(KeyCode::KeyX, 2), (KeyCode::KeyY, 1), (KeyCode::KeyZ, 3)] {
        for _ in 0..times {
            frame(&mut app, &[axis], &[KeyCode::ArrowRight]);
        }
    }
    let from = CellPosition::new(1, 1, 3);
    assert_eq!(selected(&mut app), Some((entity, from)));

    let expected = |is_target: &dyn Fn(CellPosition) -> bool| {
        let cells = grid.indexes();
        let cells = cells.filter(|&index| is_target(grid.pos_from_index(index).unwrap()));
        cells.map(CellIndex::get).collect::<Vec<_>>()
    };
    let (x, y, z) = (from.x, from.y, from.z);
    let on_axes = [
        (
            KeyCode::KeyX,
            expected(&|cell| cell.x == x || (cell.y, cell.z) == (y, z)),
        ),
        (
            KeyCode::KeyY,
            expected(&|cell| cell.y == y || (cell.x, cell.z) == (x, z)),
        ),
        (
            KeyCode::KeyZ,
            expected(&|cell| cell.z == z || (cell.x, cell.y) == (x, y)),
        ),
    ];
    for (axis, expected) in on_axes {
        frame(&mut app, &[axis], &[]);
        let cells = target_cells(&mut app);
        assert_eq!(cells, expected);
    }
    for (target, index) in targets(&mut app) {
        let world = app.world();
        let centre = GridLayout::new(CELL_SIZE.to_array())
            .cell_centre(&grid, grid.pos_from_index(index).unwrap());
        assert_eq!(world.get::<ChildOf>(target).unwrap().parent(), entity);
        let translation = world.get::<Transform>(target).unwrap().translation;
        assert_eq!(translation, Vec3::from(centre));
    }

    // They disappear with the selection, even if the key is still pressed.
    frame(&mut app, &[KeyCode::KeyZ], &[KeyCode::Escape]);
    assert_eq!(targets(&mut app), []);
}

#[test]
fn the_targets_disappear_with_the_key() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    add_hex_3d(&mut app, &RegularGrid::new_hex_3d(3, 1, 3));
    frame(&mut app, &[], &[KeyCode::Tab]);
    assert_eq!(targets(&mut app), []);
    frame(&mut app, &[KeyCode::KeyX], &[]);
    let first = targets(&mut app);
    assert_eq!(first.len(), 5);
    // They stay the same entities until something changes.
    frame(&mut app, &[KeyCode::KeyX], &[]);
    assert_eq!(targets(&mut app), first);
    frame(&mut app, &[], &[]);
    assert_eq!(targets(&mut app), []);
}

#[test]
fn a_target_is_a_closed_hex_that_faces_outwards() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::Final);
    add_hex_3d(&mut app, &RegularGrid::new_hex_3d(2, 1, 2));
    frame(&mut app, &[], &[KeyCode::Tab]);
    frame(&mut app, &[KeyCode::KeyX], &[]);
    let target = target_on(&mut app, 0);
    let mesh: &Handle<Mesh> = app.world().get::<Mesh3d>(target).unwrap();
    let mesh = app.world().resource::<Assets<Mesh>>().get(mesh).unwrap();
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("the mesh has no positions");
    };
    let points: Vec<Vec3> = points.iter().copied().map(Vec3::from).collect();
    let max = points.iter().copied().reduce(Vec3::max).unwrap();
    let min = points.iter().copied().reduce(Vec3::min).unwrap();
    assert!(max.distance(CELL_SIZE * 0.45) < 0.001, "{max}");
    assert!(min.distance(CELL_SIZE * -0.45) < 0.001, "{min}");

    let mut area = Vec3::ZERO;
    let mut volume = 0.0;
    for triangle in points.as_chunks().0 {
        let &[a, b, c] = triangle;
        let normal = (b - a).cross(c - a) / 2.0;
        assert!(normal.dot(a + b + c) > 0.0, "{triangle:?} faces the inside");
        area += normal;
        volume += normal.dot(a) / 3.0;
    }
    // The sum of the areas of a closed surface is 0.
    assert!(area.length() < 0.001, "{area}");
    // A hex covers 3/4 of the box around it.
    let expected = CELL_SIZE.element_product() * 0.75 * 0.9_f32.powi(3);
    assert!((volume - expected).abs() < 0.001, "{volume}");
}

#[test]
fn the_2d_targets_cover_a_row_and_a_column() {
    let mut app = new_app::<Hex2D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_hex_2d(4, 3);
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::new();
    models.create(SocketsHex2D::Mono(socket));
    let generator = GeneratorBuilder::new()
        .with_rules(RulesBuilder::new_hex_2d(models, sockets).build().unwrap())
        .with_grid(grid.clone())
        .build()
        .unwrap();
    let view = DebugGridView2dBundle {
        view: DebugGridView::new(Color::WHITE, Vec3::new(10.0, 20.0, 3.0)),
        ..Default::default()
    };
    app.world_mut().spawn((grid, generator, view));
    frame(&mut app, &[], &[KeyCode::Tab]);

    for (axis, expected) in [
        (KeyCode::KeyX, vec![0, 1, 2, 3, 4, 8]),
        (KeyCode::KeyY, vec![0, 1, 2, 3, 4, 8]),
        (KeyCode::KeyZ, (0..12).collect()),
    ] {
        frame(&mut app, &[axis], &[]);
        assert_eq!(target_cells(&mut app), expected);
    }
    let target = target_on(&mut app, 4);
    let world = app.world();
    let translation = world.get::<Transform>(target).unwrap().translation;
    // The second row is shifted by half a cell, and 3/4 of a cell higher.
    assert!(
        translation.distance(Vec3::new(10.0, 25.0, 4.5)) < 0.001,
        "{translation}"
    );
    let size = world.get::<Sprite>(target).unwrap().custom_size.unwrap();
    assert!(
        (size.x - 9.0).abs() < 0.001 && (size.y - 13.5).abs() < 0.001,
        "{size}"
    );
}

#[test]
fn the_2d_targets_stay_in_the_layer_of_the_selection() {
    let mut app = new_app::<Cartesian3D>(GenerationViewMode::Final);
    let grid = RegularGrid::new_cartesian_3d(3, 2, 2);
    let mut sockets = SocketCollection::new();
    let socket = sockets.create();
    sockets.add_connection(socket, [socket]);
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian3D::Mono(socket));
    let generator = GeneratorBuilder::new()
        .with_rules(
            RulesBuilder::new_cartesian_3d(models, sockets)
                .build()
                .unwrap(),
        )
        .with_grid(grid.clone())
        .build()
        .unwrap();
    app.world_mut()
        .spawn((grid, generator, DebugGridView2dBundle::default()));
    frame(&mut app, &[], &[KeyCode::Tab]);
    // The second layer starts at the cell 6.
    frame(&mut app, &[KeyCode::KeyZ], &[KeyCode::ArrowRight]);

    for (axis, expected) in [
        (KeyCode::KeyX, vec![6, 7, 8, 9]),
        (KeyCode::KeyZ, (6..12).collect()),
    ] {
        frame(&mut app, &[axis], &[]);
        assert_eq!(target_cells(&mut app), expected);
    }
}

/// Sends the messages of the mouse in one frame, and runs the systems of the brush.
fn paint_frame(app: &mut App, clicked: Option<Entity>, over: Option<Entity>) -> bool {
    let world = app.world_mut();
    if let Some(cell) = clicked {
        world.write_message(CellSelectedMessage(cell));
    }
    if let Some(cell) = over {
        world.write_message(CellOverMessage(cell));
    }
    frame(app, &[KeyCode::KeyX], &[]);
    app.world().resource::<EditorContext>().painting
}

#[test]
fn the_editor_only_paints_on_an_unfinished_grid() {
    use bevy::ecs::schedule::IntoScheduleConfigs;

    let view_mode = GenerationViewMode::Final;
    let mut app = new_app_with((
        debug_plugin::<Hex3D>(view_mode),
        debug_plugin::<Cartesian2D>(view_mode),
    ));
    // The systems of the other coordinate system change nothing.
    app.add_systems(
        PostUpdate,
        (
            editor::update_painting_state::<Hex3D>,
            editor::update_painting_state::<Cartesian2D>,
            editor::paint::<Hex3D>,
            editor::paint::<Cartesian2D>,
        )
            .chain(),
    );
    let entity = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(3, 1, 3));
    frame(&mut app, &[], &[KeyCode::Tab]);
    frame(&mut app, &[KeyCode::KeyX], &[]);
    let [first, second] = [0, 1].map(|index| target_on(&mut app, index));
    assert!(!paint_frame(&mut app, Some(first), Some(first)), "no brush");

    let world = app.world_mut();
    let generator = world.get::<Generator<Hex3D>>(entity).unwrap();
    let models = generator.model_variations_on(CellIndex::new(0));
    let brush = ModelBrush {
        info: models[1].info.clone(),
        instance: ModelInstance {
            model_index: models[1].index,
            rotation: models[1].rotations[0],
        },
    };
    world.resource_mut::<EditorContext>().model_brush = Some(brush);
    let remaining = |app: &App, index| {
        let generator = app.world().get::<Generator<Hex3D>>(entity).unwrap();
        generator.model_variations_on(CellIndex::new(index))
    };

    assert!(!paint_frame(&mut app, None, Some(second)), "no click");
    assert_eq!(remaining(&app, 1).len(), 2);
    assert!(paint_frame(&mut app, Some(second), Some(second)));
    let [model] = &remaining(&app, 1)[..] else {
        panic!("the cell is not painted");
    };
    assert_eq!(model.index, models[1].index);
    assert_eq!(remaining(&app, 0).len(), 2);

    let mut generator = app.world_mut().get_mut::<Generator<Hex3D>>(entity).unwrap();
    generator.generate_grid().unwrap();
    assert_eq!(generator.cells_left(), 0);
    let first = target_on(&mut app, 0);
    assert!(!paint_frame(&mut app, Some(first), Some(first)), "finished");

    // The painted model is still there when the generation starts again.
    let mut generator = app.world_mut().get_mut::<Generator<Hex3D>>(entity).unwrap();
    generator.reinitialize();
    assert_eq!(remaining(&app, 1).len(), 1);
    // The last click selected another cell, so the targets change.
    assert!(!paint_frame(&mut app, None, None));
    let first = target_on(&mut app, 0);
    assert!(paint_frame(&mut app, Some(first), None));
    assert_eq!(remaining(&app, 0).len(), 1, "a click paints");

    // The button was already released in the frame of the click.
    assert!(!paint_frame(&mut app, None, None));
    let buttons = |app: &mut App, change: fn(&mut ButtonInput<MouseButton>)| {
        change(&mut app.world_mut().resource_mut::<ButtonInput<MouseButton>>());
    };
    let first = target_on(&mut app, 0);
    buttons(&mut app, |buttons| buttons.press(MouseButton::Left));
    assert!(paint_frame(&mut app, Some(first), None));
    assert!(paint_frame(&mut app, None, None), "the button is pressed");
    buttons(&mut app, |buttons| buttons.release(MouseButton::Left));
    assert!(!paint_frame(&mut app, None, None), "the button is released");

    let touch = |app: &mut App, phase: TouchPhase| {
        app.world_mut().write_message(TouchInput {
            phase,
            position: Vec2::ZERO,
            window: Entity::PLACEHOLDER,
            force: None,
            id: 0,
        });
    };
    let first = target_on(&mut app, 0);
    touch(&mut app, TouchPhase::Started);
    assert!(paint_frame(&mut app, Some(first), None));
    assert!(paint_frame(&mut app, None, None), "the finger is down");
    touch(&mut app, TouchPhase::Ended);
    assert!(!paint_frame(&mut app, None, None), "the finger is up");
}

#[test]
fn a_grid_completed_by_painting_starts_again_at_the_next_run() {
    let mut app = new_app::<Hex3D>(GenerationViewMode::StepByStepManual);
    let entity = add_hex_3d(&mut app, &RegularGrid::new_hex_3d(2, 1, 1));
    frame(&mut app, &[], &[KeyCode::Tab]);
    frame(&mut app, &[KeyCode::KeyX], &[]);
    // The user can also paint while the generation runs.
    let mut control = app.world_mut().resource_mut::<GenerationControl>();
    control.status = GenerationControlStatus::Ongoing;
    let generator = app.world().get::<Generator<Hex3D>>(entity).unwrap();
    let model = &generator.model_variations_on(CellIndex::new(0))[0];
    let brush = ModelBrush {
        info: model.info.clone(),
        instance: ModelInstance {
            model_index: model.index,
            rotation: model.rotations[0],
        },
    };
    app.world_mut().resource_mut::<EditorContext>().model_brush = Some(brush);
    for (index, is_complete) in [(1, false), (0, true)] {
        let cell = target_on(&mut app, index);
        paint_frame(&mut app, Some(cell), None);
        let control = app.world().resource::<GenerationControl>();
        assert_eq!(control.need_reinit.contains(&entity), is_complete);
        // Without the pause, the next step would clear the grid.
        let is_paused = control.status == GenerationControlStatus::Paused;
        assert_eq!(is_paused, is_complete);
        // The click selected another cell, so the targets change.
        paint_frame(&mut app, None, None);
    }
}

#[test]
fn a_painted_cell_can_make_the_generation_fail() {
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
    let model = &generator.model_variations_on(CellIndex::new(0))[0];
    let brush = ModelBrush {
        info: model.info.clone(),
        instance: ModelInstance {
            model_index: model.index,
            rotation: model.rotations[0],
        },
    };
    let mut app = new_app::<Cartesian2D>(GenerationViewMode::Final);
    let view = DebugGridView2dBundle::default();
    let entity = app
        .world_mut()
        .spawn((grid, generator, observer, view))
        .id();
    frame(&mut app, &[], &[KeyCode::Tab]);
    frame(&mut app, &[KeyCode::KeyX], &[]);
    app.world_mut().resource_mut::<EditorContext>().model_brush = Some(brush);
    let cell = target_on(&mut app, 1);
    paint_frame(&mut app, Some(cell), None);
    let control = app.world().resource::<GenerationControl>();
    assert!(control.need_reinit.contains(&entity));

    // The user cannot paint on it any more.
    paint_frame(&mut app, None, None);
    let cell = target_on(&mut app, 0);
    assert!(!paint_frame(&mut app, Some(cell), None));
}

/// Presses the key of a step once on a grid of 2x3 cells, and returns how many cells have no model
/// yet. A step chooses the model of a cell, which also decides the other cell of its row: one of
/// them has the model 0, and the other one the model 1.
fn cells_left_after_a_step(seed: u64, void_models: &[usize], skip_void_cells: bool) -> usize {
    let mut app = new_app::<Cartesian2D>(GenerationViewMode::StepByStepManual);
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
    let grid = RegularGrid::new_cartesian_2d(2, 3);
    let mut builder = GeneratorBuilder::new()
        .with_rules(
            RulesBuilder::new_cartesian_2d(models, sockets)
                .build()
                .unwrap(),
        )
        .with_grid(grid.clone())
        .with_rng(RngMode::Seeded(seed));
    let observer = builder.add_queued_observer();
    let generator = builder.build().unwrap();
    let void_models = void_models.iter().copied().map(ModelIndex::new);
    let void_cells = VoidCells(void_models.collect());
    let entity = app
        .world_mut()
        .spawn((grid, generator, observer, void_cells))
        .id();
    let mut control = app.world_mut().resource_mut::<GenerationControl>();
    control.status = GenerationControlStatus::Ongoing;
    control.skip_void_cells = skip_void_cells;
    app.update();
    frame(&mut app, &[], &[KeyCode::ArrowDown]);
    let generator = app.world().get::<Generator<Cartesian2D>>(entity).unwrap();
    generator.cells_left()
}

#[test]
fn a_step_ends_with_the_first_visible_cell() {
    for seed in 0..8 {
        assert_eq!(cells_left_after_a_step(seed, &[1], true), 4, "seed {seed}");
    }
    assert_eq!(cells_left_after_a_step(0, &[0, 1], true), 0);
    assert_eq!(cells_left_after_a_step(0, &[0, 1], false), 4);
}
