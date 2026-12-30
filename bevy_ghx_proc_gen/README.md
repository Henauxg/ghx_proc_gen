<div align="center">

# Bevy Ghx Proc(edural) Gen(eneration)

[![Bevy tracking](https://img.shields.io/badge/Bevy%20tracking-released%20version-lightblue)](https://bevy.org/learn/quick-start/plugin-development/#main-branch-tracking)
[![bevy_ghx_proc_gen on crates.io](https://img.shields.io/crates/v/bevy_ghx_proc_gen)](https://crates.io/crates/bevy_ghx_proc_gen)
[![bevy_ghx_proc_gen on docs.io](https://docs.rs/bevy_ghx_proc_gen/badge.svg)](https://docs.rs/bevy_ghx_proc_gen)


[`Bevy`](https://github.com/bevyengine/bevy) plugins and utilities for [`ghx_proc_gen`](../README.md), on square and hex grids in 2D and 3D

</div>

# Bevy quickstart

```
cargo add bevy_ghx_proc_gen
```

1) Create the `Rules`, the `RegularGrid` and the `Generator` in a startup system, as in the steps `1`, `2` and `3` of the `ghx_proc_gen` [Quickstart](../README.md#quickstart). `bevy_ghx_proc_gen` exports `ghx_proc_gen` as `proc_gen`. Give a copy of the grid to the generator with `.with_grid(grid.clone())`, because step `4` also adds the grid to the entity. The simple plugins do not need this component, but the debug plugins do. Keep the index of the white model, and an instance of the black one, which `with_initial_cells` accepts:
```rust
let white_model = models.create(SocketsCartesian2D::Mono(white)).index();
let black_model = models.create(SocketsCartesian2D::Mono(black)).instance();
```
2) Add the plugins that run the generator and spawn the assets. Their type parameters are the coordinate system of the grid and the type of the assets:
```rust
app.add_plugins(ProcGenSimplePlugins::<Cartesian2D, PbrMesh>::default());
```
3) In the startup system, say what to spawn for each model with a `ModelsAssets`:
```rust
let mesh = meshes.add(Cuboid::from_length(1.0));
let mut models_assets = ModelsAssets::new();
for (model, color) in [
    (white_model, Color::WHITE),
    (black_model.model_index, Color::BLACK),
] {
    let (mesh, material) = (mesh.clone(), materials.add(color));
    models_assets.add_asset(model, PbrMesh { mesh, material });
}
```
4) Spawn an entity with the grid, the generator and a `CellsSpawner`, which contains the assets and the size of a cell. The plugins generate the grid, and spawn the assets as children of this entity:
```rust
commands.spawn((
    Transform::from_xyz(-4.0, -4.0, 0.0),
    grid,
    generator,
    CellsSpawner::new(models_assets, Vec3::ONE, Vec3::ONE),
));
```
<p align="center">
  <img alt="bevy_chess_board_pattern" src="../docs/assets/bevy_chess_board_pattern.png">
</p>

- See the full source code of this example [here](../bevy_examples/chessboard/chessboard.rs).
- For more information, check out the `bevy_ghx_proc_gen` [crate documentation](https://docs.rs/bevy_ghx_proc_gen/latest/bevy_ghx_proc_gen) or the other [examples](../README.md#examples).
- Most systems, components and resources are public, so you can use them in your own plugins.

# Hex grids

The plugins work in the same way on hex grids. Use `Hex2D` or `Hex3D` as their coordinate system:

```rust
app.add_plugins(ProcGenSimplePlugins::<Hex3D, PbrMesh>::default());
```

The cell size of a `CellsSpawner` is the size of the box around a cell. For regular hexes, `GridLayout::regular` calculates it from the width of a cell. Hexes have a pointy top by default. For a flat top, use `CellsSpawner::with_hex_top`, and set `hex_top` in the `DebugGridView` too if you have one.

See the example [`hex-island`](../bevy_examples/hex-island/hex-island.rs).

# Bevy plugins

`ghx_proc_gen` **does not need** a plugin to work. These plugins are a quick way to get started, and help you to debug your generations:

- `ProcGenSimplePlugins` generate each grid at once, and spawn the assets of its cells. See [their sources](src/simple_plugin.rs).

- `ProcGenDebugPlugins` are made for demos and debugging, not for performance. They can show the generation one step at a time, where it fails, and which models still fit on a cell. See [their sources](src/debug_plugin/plugin.rs).
  - The panel "Generation tools" runs, steps and restarts the generation, changes its settings, describes the selected cell, and chooses a model to paint on the grid. It also lists the keys.
  - To paint, select a cell and choose a model. Then hold X, Y or Z, and click on one of the cells that appear.
  - The entity of the generator also needs a `QueuedObserver` and a `DebugGridView3dBundle`. With a `Camera2d`, use a `DebugGridView2dBundle` instead, which does not support `Hex3D`. Give the view the same cell size as the `CellsSpawner`.
  - The generation starts paused. Click on Run, or press Space. To start it from your code, insert the resource `GenerationControl` with the status `GenerationControlStatus::Ongoing`.
  - For grids of several coordinate systems, such as square and hex grids, add the `ProcGenDebugPlugins` and the `GridDebugPlugin` once for each coordinate system. The `ProcGenDebugPlugins` share the settings of the first one.
  - You can change the keys with the resource `ProcGenKeyBindings`. Insert it before the app starts, so that the panel shows your keys. Most other settings are in other resources.
  - The plugins need the `GridDebugPlugin` of [`bevy_ghx_grid`](https://github.com/Henauxg/ghx_grid), which draws the grid and the cursors. With the feature `picking`, they need the picking plugin of Bevy for your assets, such as `MeshPickingPlugin`. This crate exports `bevy_ghx_grid`.
  - Add the `DefaultPlugins` before the `ProcGenDebugPlugins`, because the panel needs them.
  - The panel uses the widgets of `bevy_feathers`, with the theme of your app if it has a `UiTheme`. If your app adds the `FeathersPlugins`, add them before the `ProcGenDebugPlugins`. If your camera reacts to the mouse, use the condition `is_pointer_over_tools_panel` to ignore the mouse over the panel.
  - The widgets control the mouse cursor. If your app has its own cursor, insert it as the resource `DefaultCursor` of Bevy.
  - To remove the panel, set `has_tools_panel` to `false` in the `DebugPluginConfig`.

<div align="center">
  
<img alt="The panel Generation tools beside a partly generated grid of islands" src="https://github.com/Henauxg/ghx_proc_gen/raw/main/docs/assets/generation_tools.jpg">

Painting models, in videos of an earlier version with its former panel:
  
https://github.com/Henauxg/ghx_proc_gen/assets/19689618/b2f15673-e6aa-4a1d-94f7-a98c903a7591

https://github.com/Henauxg/ghx_proc_gen/assets/19689618/5fa26a8f-7454-4574-9cc3-f6f77fdd0049

</div>

# Cargo features

*Find the list and description in [Cargo.toml](Cargo.toml)*

All of them are on by default:

- `default-bundle-inserters`: implements `BundleInserter` for images, scenes and meshes. Disable the feature if you do not need them, or if you want to write your own implementations.
- `reflect`: derives `Reflect` for common types of `ghx_proc_gen` and `ghx_grid`.
- `simple-plugin`: compiles the `ProcGenSimplePlugins`.
- `debug-plugin`: compiles the `ProcGenDebugPlugins` and the `GridDebugPlugin`.
- `picking`: selects cells with the mouse in the `ProcGenDebugPlugins`.
- `tools-panel`: adds the panel "Generation tools" to the `ProcGenDebugPlugins`.
- `log`: logs the result of each generation.

*See also the [main crate](../README.md#cargo-features) cargo features*

# Compatible Bevy versions

Compatibility with Bevy versions:

| ghx_proc_gen | bevy_ghx_proc_gen | bevy |
| :----------- | :---------------- | :--- |
| 0.13         | 0.13              | 0.20 |
| 0.12         | 0.12              | 0.20 |
| 0.11         | 0.11              | 0.20 |
| 0.10         | 0.10              | 0.20 |
| 0.9          | 0.9               | 0.19 |
| 0.8          | 0.8               | 0.18 |
| 0.7          | 0.7               | 0.17 |
| 0.6          | 0.6               | 0.16 |
| 0.5          | 0.5               | 0.15 |
| 0.4          | 0.4               | 0.14 |
| 0.2-0.3      | 0.2-0.3           | 0.13 |
| 0.1          | 0.1               | 0.12 |

The [changelog](https://github.com/Henauxg/ghx_proc_gen/blob/main/CHANGELOG.md) lists the changes of each version, and how to update from the previous one.

# License

bevy-ghx-proc-gen is free and open source. All code in this repository is dual-licensed under either:

* MIT License ([LICENSE-MIT](../LICENSE-MIT) or [http://opensource.org/licenses/MIT](http://opensource.org/licenses/MIT))
* Apache License, Version 2.0 ([LICENSE-APACHE](../LICENSE-APACHE) or [http://www.apache.org/licenses/LICENSE-2.0](http://www.apache.org/licenses/LICENSE-2.0))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
