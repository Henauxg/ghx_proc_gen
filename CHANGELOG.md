# Changelog

## Version 0.13.0 (not released)

The debug plugin has a new panel, "Generation tools", made with `bevy_feathers`. It replaces the panel made with `bevy_egui`.

`ghx_proc_gen` has no change. If your app also depends on it directly, raise both versions together.

#### bevy-ghx-proc-gen

##### Added

- The panel "Generation tools", with the feature `tools-panel`, which is on by default. Besides the selected cell and the models to paint, it shows the progress, and it can run, step and restart the generation, change its settings, and list the keys
- `GenerationRequest`, a message that generates one step, or starts again and only keeps the initial cells and the painted ones
- `GenerationControlStatus::toggle`
- `GenerationViewMode` can change while the app runs
- The step key also works while the generation is paused, with every `GenerationViewMode`
- Keys that show or hide the panel (F1), the grids (F2) and the markers (F3), in `ProcGenKeyBindings`
- `is_pointer_over_tools_panel`, a condition for the systems of a camera that must ignore the mouse over the panel

##### Changed

- `CursorUiMode::None` is the default, because the panel describes the selected cell. To keep the text next to the cursors, choose `CursorUiMode::Overlay`
- The text of `CursorUiMode::Panel` is at the bottom left of the screen instead of the bottom right
- The debug plugin handles the keys F1, F2 and F3 itself. If your app already runs `toggle_editor`, `toggle_debug_grids_visibilities` or `toggle_grid_markers_visibilities` with one of these keys, remove your system. Otherwise, each press toggles twice, and nothing changes
- `DebugPluginConfig` has the new field `has_tools_panel`, and `ProcGenKeyBindings` has `toggle_panel`, `toggle_grids` and `toggle_markers`. If your app lists every field, add them, or end with `..Default::default()`
- Add the `DefaultPlugins` before the debug plugin, because the panel needs them. In an app without a user interface, set `has_tools_panel` to `false`
- The systems of the brush run in `PostUpdate` instead of `EguiPrimaryContextPass`, the schedule of `bevy_egui`
- If your app adds `read_cursor_move_from_keybinds` itself, run the new system `forget_cursor_move` before it. The parameters of `paint` and `update_painting_state` change, and `paint` needs the resource `GenerationControl`
- `StepByStepTimed` and `ErrorMarkers` always exist, whatever the `GenerationViewMode`. A generation that fails with `GenerationViewMode::Final` now also shows where
- `bevy_feathers` controls the mouse cursor of the windows. If your app has its own cursor, insert it as the resource `DefaultCursor` of Bevy
- A web build now needs the feature `wasm_js` of `getrandom` 0.4, which `bevy_egui` turned on before. Add `getrandom = { version = "0.4", features = ["wasm_js"] }` to the dependencies of your app
- If your app uses Bevy without its default features, but with `tonemapping_luts` or another feature that needs `zstd`, also turn on the feature `zstd_rust` of `bevy`. `bevy_egui` turned it on before

##### Fixed

- The brush stayed when another grid became active, with a model of the first grid. It is now removed
- After the user completed a grid by painting, the generation only started again at the second run
- When a painted cell made the generation fail, the first run only reported the failure again

##### Removed or renamed

| 0.12 | 0.13 |
| --- | --- |
| the feature `egui-edit` | the feature `tools-panel` |
| `EguiPlugin` in your app, for the debug plugin | not needed |
| the export `bevy_egui` | none: add `bevy_egui` to your dependencies if you use it |
| `debug_plugin::egui_editor` | `debug_plugin::editor` for the brush, and `debug_plugin::tools_panel` for the panel |
| `EditorConfig`, `editor_enabled`, `toggle_editor` | `ToolsPanelConfig`, `tools_panel_enabled`, `toggle_tools_panel` |
| `draw_edition_panel` | none |

## Version 0.12.0 (2026-12-30)

### All crates

- Updated `ghx_grid` to 0.12, which renames `GridIndex` to `CellIndex` and `GridPosition` to `CellPosition`, and where the indexes of cells, directions and rotations are types of their own. Its [changelog](https://github.com/Henauxg/ghx_grid/blob/main/crates/ghx_grid/CHANGELOG.md) explains how to update
- The index of a cell is a type of its own instead of another name for `usize`. Create one with `CellIndex::new(4)`, and get its number with `index.get()`. The type changes in:
  - `GeneratedCell`, `GeneratorError`, `GenerationUpdate::Failed` and `CellSetError`
  - the methods of the generator, `GeneratorBuilder::with_initial_cells` and `GeneratorBuilder::with_initial_cells_raw`
  - the grids that `generate_grid`, `to_grid_data` and `QueuedStatefulObserver::grid_data` return: replace `grid[0]` with `grid[CellIndex::new(0)]`
  - `GridCell` and the argument `cell_index` of `spawn_cell`, in `bevy_ghx_proc_gen`
  - `TargetedCell::index`, `ActiveCursorTargets::from_cell` and the argument `cell_index` of `spawn_marker_and_create_cursor`, in the debug plugin

#### ghx-proc-gen

##### Changed

- The type of the grid in `Generator` and `QueuedStatefulObserver` is `RegularGrid` by default, as in `GridData`: `Generator<Cartesian2D>` is the same type as `Generator<Cartesian2D, RegularGrid<Cartesian2D>>`. Code that names the grid still compiles
- The generator chooses the next cell without looking at every cell, with each `CellSelectionHeuristic`. The time no longer grows with the square of the number of cells. For example, the rules of the example `pillars` fill a grid of 30 x 7 x 70 cells in 5 ms instead of 191 ms
- With the same seed, the generator gives other results than in version 0.11, because of the new version of `rand` and the new choice of the next cell. To keep a map, save the generated grid instead of its seed. On the example `canyon`, the generation fails as often as before
- Updated `rand` to 0.10, `thiserror` to 2 and `ndarray` to 0.17. A web build now needs the feature `wasm_js` of `getrandom` 0.4, instead of the feature `js` of `getrandom` 0.2. The feature `egui-edit` of `bevy_ghx_proc_gen`, which is on by default, already turns it on

##### Fixed

- With `CellSelectionHeuristic::Random`, the same seed gave other results on 32-bit targets, such as web builds, than on 64-bit ones
- `CellSelectionHeuristic::MinimumEntropy` chose cells too early or too late if a model weighed much more than the others, such as a million times more

#### bevy-ghx-proc-gen

##### Changed

- Updated `bevy_ghx_grid` to 0.12, which no longer has the message `MarkerDespawnEvent`. Its [changelog](https://github.com/Henauxg/ghx_grid/blob/main/crates/bevy_ghx_grid/CHANGELOG.md) explains how to replace it
- The systems of the debug plugin that remove markers use commands instead of this message, so their parameters change. If you add `picking_update_cursors_position` yourself, run it after `dequeue_generation_updates`

## Version 0.11.0 (2026-12-29)

This version generates hex grids, in 2D and 3D. It renames many items, without deprecated aliases. With the same seed, a square grid gets the same models as in version 0.10, except where a fix below changes the result.

### All crates

- Updated `ghx_grid` to 0.11. Its [changelog](https://github.com/Henauxg/ghx_grid/blob/main/crates/ghx_grid/CHANGELOG.md) lists the new names of the grid types
- The manifests give the oldest supported version of Rust: 1.95 for `ghx_proc_gen` and 1.97.1 for `bevy_ghx_proc_gen`. The features `bevy` and `reflect` of `ghx_proc_gen` also need 1.97.1, because Bevy does

#### ghx-proc-gen

##### Added

- Hex grids: `RulesBuilder::new_hex_2d` and `RulesBuilder::new_hex_3d`, with `SocketsHex2D` and `SocketsHex3D`
- `CellSetError::OutsideGrid`, for a position outside the grid
- `GeneratorBuilderError::InvalidGridShape`, for an initial grid that has the right number of cells but not the same size on each axis. Its models were given to the wrong cells before
- `RulesBuilderError::InvalidRotation`, for a connection with a rotation that the coordinate system does not have
- `MAX_MODEL_WEIGHT`, the largest weight of a model
- `ModelIndex::new` and `ModelVariantIndex::new`
- `Debug` for the builders, the rules, the generator and the observers, `Clone` for `RulesBuilder` and `Rules`, and `Default` for `CellSelectionHeuristic`
- `PartialEq` for the errors, `GeneratedCell`, `GenerationInfo`, `GenerationUpdate`, `ModelInfo` and `ModelVariations`

##### Fixed

- Without an observer, `to_grid_data` could return `None` after `generate`.
- Without an observer, `set_and_propagate_collected` left out the cell that the caller set, and `build_collected` and `reinitialize_collected` left out the initial cells.
- With a single model, the generator reported no cell.
- Without an observer, a second call of `generate` or `generate_grid` could return the same grid again. It now always starts again with the next seed. With an observer, the first call could discard a grid that the initial cells or `set_and_propagate` had completed, and generate another one.
- On a finished generation, `set_and_propagate` with `memorized` set to `true` stored the request without checking it. The next generation could then panic. A cell of a finished generation now only accepts the model that it has. To choose another one, first call `reinitialize`.
- A model index equal to the number of models was accepted. It now gives `CellSetError::InvalidModelIndex`.
- A weight that is infinite or `NaN` made the generation panic. Weights now have a maximum, and `NaN` becomes the minimum.
- With tiny weights, or weights that are very different from each other, the heuristic `MinimumEntropy` could stop before the grid was complete, or choose other cells than it should.

##### Renamed

| 0.10 | 0.11 |
| --- | --- |
| `NodeSetError`, `InitialNodeSetError`, `InvalidNodeIndex` | `CellSetError`, `InitialCellSetError`, `InvalidCellIndex` |
| `generator::node_heuristic::NodeSelectionHeuristic` | `generator::cell_heuristic::CellSelectionHeuristic` |
| `GeneratedNode` | `GeneratedCell` |
| `node_index`, in `GeneratorError` and `GeneratedNode` | `cell_index` |
| `with_node_heuristic` | `with_cell_heuristic` |
| `with_initial_nodes`, `with_initial_nodes_raw` | `with_initial_cells`, `with_initial_cells_raw` |
| `nodes_left` | `cells_left` |
| `get_models_on` | `models_on`, which returns an iterator |
| `get_models_variations_on` | `model_variations_on`, which no longer returns the number of models |
| `to_template` | `into_template` |
| `GenInfo` | `GenerationInfo` |
| `Rules::name_str` | `Rules::name` |
| `ModelTemplate::rotated(rotation, axis)`, in 3D | `rotated_around(axis, rotation)`, or `rotated(rotation)` for the default axis |

##### Removed

| 0.10 | Use instead |
| --- | --- |
| `NodeIndex` | `ghx_grid::grid::GridIndex` |
| `Generator::builder` | `GeneratorBuilder::new` |
| `ModelRotation` | `CartesianRotation` or `HexRotation` in the models and the rules, and `GridRotation` in the results |
| `ALL_MODEL_ROTATIONS` | `CartesianRotation::ALL`, with the trait `Rotation` |
| `ModelRotation::value`, and `Display` for `ModelRotation` | `rad().to_degrees().round()` |
| `ModelRotation::rotate` | `rotation = rotation.rotated(by)`. On `CartesianRotation` and `HexRotation`, `rotated`, `next`, `index` and `rad` need the trait `ghx_grid::rotation::Rotation` |
| `CARTESIAN_2D_ROTATION_AXIS` | `CoordinateSystem::up` |
| `with_initial_grid_raw` | `with_initial_grid`, which accepts indexes |
| `ModelVariation`, `builder::Set` | Nothing. No function of the public API used `ModelVariation` |
| `From<SocketsCartesian2D>` and `From<SocketsCartesian3D>` for `Vec<Vec<Socket>>` | Nothing. `into_template` creates a `ModelTemplate` |
| `Default` for `ModelInstance`, with the feature `bevy` | A `ModelInstance` with the fields that you need |

##### Changed

The rotations come from `ghx_grid`. They work in the same way on square and hex grids:

```rust
// 0.10
use ghx_proc_gen::generator::model::ModelRotation;

models
    .create(sockets)
    .with_rotations([ModelRotation::Rot0, ModelRotation::Rot90]);
let is_turned = instance.rotation == ModelRotation::Rot90;

// 0.11
use ghx_proc_gen::ghx_grid::cartesian::rotation::CartesianRotation;

models
    .create(sockets)
    .with_rotations([CartesianRotation::Rot0, CartesianRotation::Rot90]);
let is_turned = instance.rotation == CartesianRotation::Rot90.into();
```

`set_and_propagate` and `set_and_propagate_collected` take a `Persistence` instead of a `bool`. Replace `true` with `Persistence::EveryGeneration`, and `false` with `Persistence::CurrentGeneration`:

```rust
// 0.10
generator.set_and_propagate(cell, model, true)?;

// 0.11
use ghx_proc_gen::generator::Persistence;

generator.set_and_propagate(cell, model, Persistence::EveryGeneration)?;
```

- `ModelIndex` and `ModelVariantIndex` are types of their own instead of aliases of `usize`, so that one cannot replace the other by mistake. `get` returns the number, for example `icons[instance.model_index.get()]`.
- `GeneratorBuilder` has two type parameters instead of four: the rules and the grid.
- `CellSetError::InvalidModelRef`, `CellSetError::IllegalModel` and `GeneratorBuilderError::InvalidGridSize` have named fields.
- The methods that took a `Vec` accept any iterator, such as an array.
- `Rules::name` returns `None` for a model without a name.
- The text of `ModelVariations` contains the rotations in degrees, such as `rotations: 90, 270`.
- `GeneratorError`, `GeneratedCell`, `GenerationInfo`, `ModelInfo` and `ModelVariations` are `non_exhaustive`, so another crate cannot build them.
- `tracing` is only a dependency if the feature `debug-traces` is on.

#### bevy-ghx-proc-gen

##### Added

- The plugins work on every grid of `ghx_grid`: square or hex, in 2D or 3D. The keyboard moves the selection along the rows, the columns and the layers of a hex grid
- One app can have a debug plugin for each coordinate system, for example for square and hex grids. They share the keys, the selection and the settings
- `CellsSpawner::hex_top` and `with_hex_top`, for hexes with a pointy or a flat top
- `CellsSpawner::layout`, which converts between cells and points
- `Clone` for `ModelsAssets`, and `Debug` for the public types
- The feature `picking` turns on the features of Bevy that it needs: `bevy_pbr` and `bevy_sprite`

##### Fixed

- The key that selects the next grid could skip grids. It now goes through all of them, always in the same order.
- The first click of the editor's brush did not always paint, and a click on the selected cell never did.
- When one generator was done, another one could start again with an empty grid.
- After the active generator was despawned or removed, the debug plugin did not choose another one.
- Without a selection, the keyboard could select a cell of a grid that was not the active one.
- The panel of the cursors always ended with `N/A`.
- With `skip_void_cells`, a step could stop on a model with an empty list of assets.
- The key that selects the next grid panicked if there was no grid.
- The information about a cell could come from another grid, and did not change when another cell got its model.
- The information about the cell of a cursor, in the panel or next to the cursor, could appear one frame too late.
- The information next to a cursor stayed on the screen when its cell was behind the camera, or when the plugin could no longer choose a camera.
- With two cameras, the information next to the cursors used the camera without `GridCursorsOverlayCamera`.
- The crate did not compile without the feature `debug-plugin`, unless `reflect` was on. It did not compile either with `debug-plugin` but without `picking`.

##### Renamed

| 0.10 | 0.11 |
| --- | --- |
| `NodesSpawner`, `node_size` | `CellsSpawner`, `cell_size` |
| `GridNode`, `VoidNodes`, `NodeBundleToClone` | `GridCell`, `VoidCells`, `CellBundleToClone` |
| `NodesGeneratedEvent`, `nodes` | `CellsGeneratedEvent`, `cells` |
| `spawn_node` | `spawn_cell` |
| `insert_default_bundle_to_spawned_nodes`, `insert_bundle_from_resource_to_spawned_nodes` | `insert_default_bundle_to_spawned_cells`, `insert_bundle_from_resource_to_spawned_cells` |
| `insert_void_nodes_to_new_generations`, `default_node_spawner`, `default_node_despawner` | `insert_void_cells_to_new_generations`, `default_cell_spawner`, `default_cell_despawner` |
| `GenerationControl::skip_void_nodes` | `skip_void_cells` |
| `ProcGenKeyBindings::prev_node`, `next_node` | `prev_cell`, `next_cell` |
| `TargetedNode` | `TargetedCell` |
| `NodeOverMessage`, `NodeOutMessage`, `NodeSelectedMessage` | `CellOverMessage`, `CellOutMessage`, `CellSelectedMessage` |
| `insert_cursor_picking_handlers_on_grid_nodes`, `update_cursor_targets_nodes`, `update_cursors_info_on_generated_nodes` | `insert_cursor_picking_handlers_on_grid_cells`, `update_cursor_targets_cells`, `update_cursors_info_on_generated_cells` |
| `ActiveCursorTargets::from_node` | `from_cell` |
| `CursorKeyboardMovementSettings::default_cooldown_ms`, `short_cooldown_ms`, `speed_up_timer_duration_ms` | `default_cooldown`, `short_cooldown`, `speed_up_delay`, which are `Duration`s |
| `GenerationViewMode::StepByStepTimed::interval_ms` | `interval`, which is a `Duration` |
| `CursorBehavior::updates_active_gen` | `updates_active_generation` |

##### Removed

- `CursorBehavior::new`. The trait now needs `Default`
- `EntityProvider`, `Flag`, `despawn_cursor_targets` and the `spawn_cursor_targets` functions. Only the debug plugin used them
- `move_selection_from_keybinds`, which is now two systems: `read_cursor_move_from_keybinds` and `move_selection`
- `handle_reinitialization_and_continue`, `handle_generation_done` and `handle_generation_error`. To react to a generation of the debug plugin, observe `CellsGeneratedEvent` or `GenerationResetEvent`

##### Changed

- Updated `bevy_ghx_grid` to 0.11. Its [changelog](https://github.com/Henauxg/ghx_grid/blob/main/crates/bevy_ghx_grid/CHANGELOG.md) lists the changes. For example, `DebugGridView::new` no longer takes `bool` parameters, and `node_size` is now `cell_size`.
- The crate only exports `bevy_ghx_grid` if the feature `debug-plugin` is on. The feature `reflect` no longer turns this dependency on.
- `BundleInserter::insert_bundle` and `BrushEvent::UpdateRotation` get a `GridRotation` instead of a `ModelRotation`. `rad` still returns the angle.
- `ModelsAssets::add_asset` and `add` take a `ModelIndex`, which is no longer a number. `Model::index` returns the index of a model:

```rust
// 0.10
models.create(sockets);
models_assets.add_asset(0, asset);

// 0.11
let model = models.create(sockets).index();
models_assets.add_asset(model, asset);
```

- `ActiveCursorTargets::axis` is a `CursorAxis` instead of a `Direction`, and the new field `grid` contains the entity of the grid.
- `CursorInfo::total_models_count` is a `usize`.
- `GenerationControl::need_reinit` contains the entities of the generators that start again, instead of a `bool`.
- `spawn_marker_and_create_cursor` takes the grid instead of a position, and returns `None` for a cell outside the grid.
- `update_painting_state` has a type parameter for the coordinate system.
- If you add the systems of the debug plugin yourself:
  - `step_by_step_timed_update` also needs `tick_step_timer`, and `switch_generation_selection_from_keybinds` also needs `mark_generations`.
  - Run `update_cursors_overlays` in `PostUpdate` instead of `Update`, after `TransformSystems::Propagate` and before `UiSystems::Content`.
  - Run `update_selection_cursor_panel_text` and `update_over_cursor_panel_text` in `PostUpdate`, before `UiSystems::Content`.
  - Run `update_cursors_info_on_cursors_changes` after `dequeue_generation_updates` and `picking_update_cursors_position`.
- `CellsSpawner`, `TargetedCell`, `CursorInfo`, `CursorOverlay`, `CursorKeyboardMovement`, `ActiveCursorTargets` and `StepByStepTimed` are `non_exhaustive`, so another crate cannot build them with their fields. Use `CellsSpawner::new` and `StepByStepTimed::new`.
- `OVER_CURSOR_SECTION_INDEX` is 1 and `SELECTION_CURSOR_SECTION_INDEX` is 2.
- The systems that do not depend on the grid no longer have a type parameter for the coordinate system.
- The editor does not paint on a finished grid, because every cell already has its model.

#### bevy-examples

- Added the example `hex-island`
- The cameras of `canyon` and `pillars` move faster

## Version 0.10.0 (2026-10-13)

###  All crates

- Updated `bevy` to 0.20
- Updated `ghx_grid` to 0.10

#### ghx-proc-gen

- `with_weight` on `ModelTemplate` and `Model` now takes an `f32` instead of a `W: Into<f32>`. With the generic parameter, a float literal such as `with_weight(0.5)` triggers the `float_literal_f32_fallback` lint, which Rust plans to turn into an error

#### bevy-ghx-proc-gen

- Updated `bevy_ghx_grid` to 0.10 and `bevy_egui` to 0.43

## Version 0.9.0 (2026-08-23)

###  All crates

- Updated `bevy` to 0.19
- Updated `ghx_grid` to 0.9
- Fixed all `clippy` warnings

#### ghx-proc-gen

- Added `Default` implementations for `SocketCollection`, `ModelCollection` and `GeneratorBuilder`

#### bevy-ghx-proc-gen

- Added `Default` implementations for `ModelsAssets` and `ProcGenSimpleRunnerPlugin`
- Updated `bevy_ghx_grid` to 0.9 and `bevy_egui` to 0.42
- `BundleInserter` is now implemented for `Handle<WorldAsset>` instead of `Handle<Scene>`, following the rename of `bevy_scene` to `bevy_world_serialization` in `bevy` 0.19
- The `default-bundle-inserters` feature now enables `bevy/bevy_world_serialization` instead of `bevy/bevy_scene`
- Added `NodeBundleToClone`, a `Resource` wrapping the `Bundle` cloned onto spawned nodes
- `insert_bundle_from_resource_to_spawned_nodes` now reads its `Bundle` from a `NodeBundleToClone` resource: its type parameter is `B: Bundle + Clone` instead of `B: Bundle + Resource + Clone`. Since `bevy` 0.19, a `Resource` is a unique `Component`, so a single type can no longer be used as both

#### bevy-examples

- `SpawningScaleAnimation` is now only a `Component`, and is inserted as a `NodeBundleToClone` resource

## Version 0.8.0 (2026-01-18)

- Updated `bevy` to 0.18
- bevy-examples: use bevy bundled `free_camera` instead of external `bevy_editor_cam`
  
## Version 0.7.0 (2026-01-18)

- Updated `bevy` to 0.17

## Version 0.6.0 (2025-06-24)

###  All crates

- Updated `ghx_grid` to 0.6
- Updated `bevy` to 0.16

#### bevy-ghx-proc-gen

- Added a `log` feature enabling logs (PR #7 by @academician)

#### bevy-examples

- Removed dependency to `bevy_ghx_utils`
- Added dependency to `bevy_editor_cam`
  
## Version 0.5.0 (2025-04-03)

###  All crates

- Updated `ghx_grid` to 0.5
- Updated `bevy` to 0.15

### `ghx_proc_gen` crate:

- Changed: `Generator::set_and_propagate`, `Generator::set_and_propagate_collected` and `GeneratorBuilderwith_initial_nodes` now take in a new generic parameter

### `bevy_ghx_proc_gen` crate:

- Simple plugin:
  - Renamed `ProcGenSimplePlugin` to `ProcGenSimpleRunnerPlugin`
  - No longer spawns nodes entities
- Debug plugin:
  - Renamed `ProcGenDebugPlugin` to `ProcGenDebugRunnerPlugin`
  - No longer spawns nodes entities
  - `VoidNodes` component is now optional on generator entities
  - Moved `GenerationViewMode`, `GenerationControlStatus`, `GenerationControl` and `StepByStepTimed` to the `generation` module
  - Internal refactor into multiple plugins (cursor, picking, generation, egui_editor)
- Removed: `AssetsBundleSpawner` and `ComponentSpawner` traits
- Added a more versatile `BundleInserter` trait
- Changed: generation runner plugins( simple & debug) now emit bevy `Event` to signal generations and resets: `GridGeneratedEvent`, `GenerationResetEvent` and `NodesGeneratedEvent`
- Added `ProcGenSpawnerPlugin` to spawn the node entities with observers
- Added `ProcGenSimplePlugins` and `ProcGenDebugPlugins` plugin groups (runner+spawner)
- Renamed the `default-assets-bundle-spawners` cargo feature to `default-bundle-inserters`

- Changed: remove `bevy_mod_picking_dependency` and use bevy 0.15 internal picking features
- Updated `bevy_egui` from 0.28.0 to 0.33.0

#### bevy-examples

- Removed the fps ui display
- Decreased the default font size 
- Changed from `bevy_ghx_utils` camera to `bevy_editor_cam` for `canyon` and `pillars`

## Version 0.4.0 (2024-11-07)

###  All crates

- Updated ghx_grid to 0.4
- Updated bevy to 0.14
  - Thanks to @a-panda-miner for the PR [#4](https://github.com/Henauxg/ghx_proc_gen/pull/4)

### `bevy_ghx_proc_gen` crate:

- Fixed: entities with `CursorTarget` are now filtered out from spawned nodes utils systems (`insert_bundle_from_resource_to_spawned_nodes`, `insert_default_bundle_to_spawned_nodes`)

## Version 0.3.0 (2024-11-07)

###  All crates

- Updated ghx_grid from 0.2.0 to 0.3.2: the generator is now generic over the grid trait
  - Thanks to @c6p for the PR https://github.com/Henauxg/ghx_proc_gen/pull/2
  - See the ghx_grid changelog here https://github.com/Henauxg/ghx_grid/blob/main/CHANGELOG.md

### `ghx_proc_gen` crate:

- Expose `ghx_grid` as public
- Enable `ghx_grid` `bevy` and `reflect` features when these features are enabled in `ghx_proc_gen`

### `bevy_ghx_proc_gen` crate:

- The bevy plugins are only implemented for `CartesianCoordinates`
- Enable `bevy/bevy_ui` when enabling the `debug-plugin` feature
- Enable `bevy_ghx_grid/reflect` when enabling the `reflect` feature

### Examples

- Update to use bevy_ghx_grid bundled within bevy_ghx_proc_gen

## Version 0.2.0 (2024-05-17)

### All crates

- Updated to bevy 0.13

### `ghx_proc_gen` crate:

- When `bevy` feature is enabled, `QueuedObserver` and `QueuedStatefulObserverare` now derive `Component`
- Model names are now part of a new `models-names` feature separate from `debug-traces`
- Added `ModelCollection` to create models from
- `Rules`:
    - Added `ModelVariantRef`
    - Added `weight` and `name_str` getters
    - Added new type `ModelInfo`
    - `RulesBuilder` now takes in a `ModelCollection`
- `GeneratorBuilder`:
    - `build` is now faillible (it checks the initial nodes + the rules for obvious impossible generations) Initialization now runs during the generator creation and
    - Added `build_collected`
    - Added `with_initial_nodes` and `with_initial_grid`
    - Can now create observers from a `GeneratorBuilder`
    - Added `NodeSetError` and `InvalidGridSize`
- `Generator`
    - Renamed `get_seed` to  `seed`
    - Added `set_and_propagate` and `set_and_propagate_collected`
    - Renamed `generate_collected` to `generate_grid`
    - Renamed `GridNode` to `GeneratedNode`
    - Functions `generate`, `generate_collected` and `generate_grid` now return how many tries it took to successfully generate
    - Added getter/setter for `max_retry_count`
    - Added `get_models_variations_on` and `get_models_on`
    - Added `ModelVariations`
    - Added `pub` `to_grid_data`
- Errors:
    - Added `GeneratorBuilderError`
    - Renamed `RulesError` to `RulesBuilderError`
    - Renamed `GenerationError` to `GeneratorError`
    - Added derive of Clone & Copy for `GeneratorError` and `RulesBuilderError`
- Updated & improved documentation
- Improved memory usage (orginal models sockets were not discarded during generation, the `Rules` now only keep what is strictly necessary)
- Examples:
    - Renamed `checkerboard` examples to `chessboard` and use the new APIs to set bottom-left tile to be a black tile

Grid:

- Extracted grid types `GridDefinition`, `GridData`, `Direction`, ... to their own crate `ghx_grid` and extracted the `GridDebugPlugin` to its own crate: `bevy_ghx_grid`. Parts of the changes are still listed here:
    - `GridDefinition`:
        - Renamed `NodeIndex` to `GridIndex`
        - Added `NodeRef` enum
        - Added `index_from_ref` function
        - Added `get_index_in_direction`
        - Added `coord_system` getter
        - Renamed `get_index_from_pos` to `index_from_pos`
        - Renamed `get_position` to `pos_from_index`
        - Renamed `get_index` to `index_from_coords`
        - Renamed `get_next_index` to `get_next_index_in_direction`
        - Function `directions` is now `pub`
    - `GridData`:
        - Added `set_all_...` functions
        - Function `reset` now accepts Clone types
    - `GridDelta`:
        - Implement Mul<i32>

### `bevy_ghx_proc_gen` crate:

- `Observed` Component removed
- `SpawnedNode`:
    - Renamed to `GridNode`
    - Added `NodeIndex` field
- `GridDebugPlugin`:
    - Renamed `DebugGridView2d`/`DebugGridView3d`  to  `DebugGridView2dBundle`/`DebugGridView3dBundle`
    - Renamed `DebugGridViewConfig3d`/`DebugGridViewConfig2d` to `DebugGridView3d`/`DebugGridView2d`
    - Renamed `Marker` to `GridMarker`
    - Changed `MarkerEvent` to `MarkerDespawnEvent`
    - `GridMarkers` are now created via ECS commands and now have a `Transform` automatically added to them.
    - Debug grids views are now properly scaled/rotated with the grid transform
    - Debug grids for Camera3d are now drawn using Gizmos too
- `ProcGenDebugPlugin`, major ergonomic update: cursors & multi-generations
    - Added cursors, with customizable UI via `CursorUiMode` (Custom, Static-UI panel, or World-UI overlay)
        - Cursors ui style can be configured through `GridCursorsUiSettings`, `SelectionCursorMarkerSettings` & `OverCursorMarkerSettings` Resources
        - Selection cursor keyboard movement can be tweaked by a `CursorKeyboardMoveCooldown` Resource
    - Added a `picking` feature:
        - enables a mouse-over cursor
        - enables picking for the selection cursor
    - Observing multiple generations is now possible properly. Switching is done via picking or keyboard event.
    - `GenerationControl` can now be paused/unpaused
    - Renamed `GenerationViewMode::StepByStepPaused` to `GenerationViewMode::StepByStepManual`
    - Added multiple new public Systems, Events, Components & Resources (`GenerationEvent`, cursor systems, …)
    - Added cursor targets
- Added `toggle_debug_grids_visibilities` utility system
- Added `toggle_grid_markers_visibilities` utility system
- Updated & improved documentation
- Examples:
    - Renamed `checkerboard` examples to `chessboard` and use the new APIs  to set bottom-left tile to be a black tile
    - Examples now use the `picking` feature
    - Added hotkey to toggle camera auto rotation
    - Added hotkey to toggle grid markers visbilities
    - Added hotkey to toggle ui

## Version 0.1.0 (2024-01-19)

Initial release