<div align="center">

# Ghx Proc(edural) Gen(eneration)

[![ghx_proc_gen on crates.io](https://img.shields.io/crates/v/ghx_proc_gen)](https://crates.io/crates/ghx_proc_gen)
[![ghx_proc_gen on doc.rs](https://docs.rs/ghx_proc_gen/badge.svg)](https://docs.rs/ghx_proc_gen)

</div>

A Rust library for 2D & 3D procedural generation on **square and hex grids** with **Model synthesis/Wave function Collapse**, also available for the [`Bevy`](https://github.com/bevyengine/bevy) engine.

<div align="center">

![canyon](https://github.com/Henauxg/ghx_proc_gen/assets/19689618/5c4f47da-4180-40da-89cf-4750304e707f)

</div>

With Model synthesis/Wave function Collapse, **adjacency constraints** are provided as an input to the algorithm, and internally, a solver (AC-4 in this case), will try to generate a solution which satisfies those constraints.

Although it can be applied to do texture synthesis (mainly with bitmaps), `ghx_proc_gen` focuses more on grid-based use-cases such as terrain or structures generation with the following goals of being:
- Fast. As much as possible, the core of the algorithm is implemented to be fast; if and when an API operation may hurt performances, this will be clearly visible.
- Output format agnostic. Models are just numbers in the core algorithm, and how you interpret them in the generator's results is up to you (3d objects, 2d sprites, texts, colors, ...).
- Ergonomic
- Well documented

# Quickstart

```sh
cargo add ghx_proc_gen
```

The [changelog](https://github.com/Henauxg/ghx_proc_gen/blob/main/CHANGELOG.md) lists the changes of each version, and how to update from the previous one.

The building pieces of a generation are called `Models`, and adjacency constraints are defined with `Sockets`. Every model has **one or more** sockets on each of its sides.

Connections are defined between sockets. Two models can be neighbours if the sockets on the sides that touch each other are connected.

Let's build a chessboard pattern:

```rust
use std::error::Error;

use ghx_proc_gen::generator::builder::GeneratorBuilder;
use ghx_proc_gen::generator::model::ModelCollection;
use ghx_proc_gen::generator::rules::RulesBuilder;
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
use ghx_proc_gen::ghx_grid::regular_grid::RegularGrid;

fn main() -> Result<(), Box<dyn Error>> {
    // 1) Create the `Rules`.
    // The collection creates the sockets, and says which ones connect.
    let mut sockets = SocketCollection::new();
    let (white, black) = (sockets.create(), sockets.create());
    // A white socket only connects to a black one, and the other way around.
    sockets.add_connection(white, [black]);

    // A white tile has a white socket on each side, and a black tile has a black one.
    let mut models = ModelCollection::new();
    models.create(SocketsCartesian2D::Mono(white));
    let black_tile = models.create(SocketsCartesian2D::Mono(black)).clone();

    let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;

    // 2) Create a grid of 8x8 cells.
    let grid = RegularGrid::new_cartesian_2d(8, 8);

    // 3) Create a `Generator`. The builder has more options.
    let mut generator = GeneratorBuilder::new()
        .with_rules(rules)
        .with_grid(grid)
        // The bottom left tile of a chessboard is black.
        .with_initial_cells([((0, 0), black_tile)])?
        .build()?;

    // 4) Generate the whole grid at once. `select_and_propagate` does it step by step.
    let (_, chessboard) = generator.generate_grid()?;

    // Print it. Row 0 is at the bottom.
    let grid = chessboard.grid();
    for y in (0..grid.size_y()).rev() {
        for x in 0..grid.size_x() {
            let icon = match chessboard.get((x, y)) {
                Some(tile) if tile.model_index.get() == 0 => "◻\u{FE0F} ",
                _ => "⬛",
            };
            print!("{icon}");
        }
        println!();
    }
    Ok(())
}
```

<p align="center">
  <img alt="chess_board_pattern" src="https://github.com/Henauxg/ghx_proc_gen/raw/main/docs/assets/chess_board_pattern.png">
</p>

For more information, check out the main [crate documentation](https://docs.rs/ghx_proc_gen/latest/ghx_proc_gen) or all the [examples](#examples).

# More details on the API

### Square and hex grids
---

The coordinate system of the grid decides which sides a model has and how it can turn:

| Grid | Rules | Sockets | Sides | Rotations |
| --- | --- | --- | --- | --- |
| `RegularGrid::new_cartesian_2d` | `RulesBuilder::new_cartesian_2d` | `SocketsCartesian2D` | 4 | `CartesianRotation`, in steps of 90° |
| `RegularGrid::new_cartesian_3d` | `RulesBuilder::new_cartesian_3d` | `SocketsCartesian3D` | 6 | `CartesianRotation`, in steps of 90° |
| `RegularGrid::new_hex_2d` | `RulesBuilder::new_hex_2d` | `SocketsHex2D` | 6 | `HexRotation`, in steps of 60° |
| `RegularGrid::new_hex_3d` | `RulesBuilder::new_hex_3d` | `SocketsHex3D` | 8 | `HexRotation`, in steps of 60° |

The grids and the rotations come from [`ghx_grid`](https://github.com/Henauxg/ghx_grid), which this crate exports.

On a hex grid, the fields `side0` to `side5` are the sockets around the cell. `side0` is on the right, and the next ones follow counter-clockwise. In 3D, a model also has the sides `up` and `down`.

### Model variations
---
A model can be allowed to turn. The rules then create a variation of the model for each of its rotations, and turn its sockets.

Let's take this rope-bridge model as an example:
<p align="center"><img alt="bridge" src="https://github.com/Henauxg/ghx_proc_gen/raw/main/docs/assets/bridge.png"></p>

```rust
use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian3D};
use ghx_proc_gen::ghx_grid::cartesian::rotation::CartesianRotation;

let mut sockets = SocketCollection::new();
let (bridge, bridge_side) = (sockets.create(), sockets.create());
let (bridge_top, bridge_bottom) = (sockets.create(), sockets.create());

let bridge_model = SocketsCartesian3D::Simple {
    x_pos: bridge_side,
    x_neg: bridge_side,
    z_pos: bridge,
    z_neg: bridge,
    y_pos: bridge_top,
    y_neg: bridge_bottom,
}
.into_template()
.with_additional_rotation(CartesianRotation::Rot90);

// Use another template to give another asset or another weight to a turned model.
let turned_bridge_model = bridge_model
    .rotated(CartesianRotation::Rot180)
    .with_weight(0.5);
```
A model has the rotation `Rot0` by default, and this one can also have the rotation `Rot90`. When the rules are built, they contain two variations of it.

The generated grid contains a `ModelInstance` for each cell, with the `model_index` of the model and its `rotation`, which is a `GridRotation`. [*[documentation](https://docs.rs/ghx_proc_gen/latest/ghx_proc_gen/generator/model/index.html)*].

### Coordinate systems & axis
---
`ghx_proc_gen` uses a **right-handed** coordinate system. The models turn counter-clockwise around the rotation axis:
- In 3D, the axis is `Y+`. For `Cartesian3D`, `RulesBuilder::with_rotation_axis` can change it.
- In 2D, the axis is `Z+` [*[documentation](https://docs.rs/ghx_proc_gen/latest/ghx_proc_gen/generator/rules/struct.RulesBuilder.html)*].

*For Bevy, see the [Unofficial bevy Cheatbook](https://bevy-cheatbook.github.io/fundamentals/coords.html).*

### Socket connections
---
As seen in the quickstart, socket connections are declared with a `SocketCollection` [*[documentation](https://docs.rs/ghx_proc_gen/latest/ghx_proc_gen/generator/socket/struct.SocketCollection.html)*].

If a model turns, its sockets that are **on** the rotation axis turn too. Connect them with `add_rotated_connection` or `add_constrained_rotated_connection`.

<p align="center"><img alt="socket_compatibility" src="https://github.com/Henauxg/ghx_proc_gen/raw/main/docs/assets/socket_compatibility.png"></p>

Rotating model **2** in the above figure causes its top socket (here `B`) to be different. The example below connects `B` to another `B` only if their **relative** rotation is 0°.

It also connects two other sockets, `model_2_top` and `model_1_bottom`, only if their relative rotation is 0° or 180°:

```rust
use ghx_proc_gen::generator::socket::SocketCollection;
use ghx_proc_gen::ghx_grid::cartesian::rotation::CartesianRotation;

let mut sockets = SocketCollection::new();
let b = sockets.create();
let (model_2_top, model_1_bottom) = (sockets.create(), sockets.create());

sockets
    .add_constrained_rotated_connection(b, [CartesianRotation::Rot0], [b])
    .add_constrained_rotated_connection(
        model_2_top,
        [CartesianRotation::Rot0, CartesianRotation::Rot180],
        [model_1_bottom],
    );
```
See for example the `bridge_start_bottom` socket in the canyon [example](#examples), which can only face outwards from a rock.

### Generator-human interaction
---
You can choose the models of some cells: before the generation with `with_initial_cells` or `with_initial_grid`, or during the generation with `set_and_propagate`. [*[bevy plugin video example](https://github.com/Henauxg/ghx_proc_gen/blob/main/bevy_ghx_proc_gen/README.md#bevy-plugins)*].

_The editor of the `ProcGenDebugPlugins` uses it._

### Observers
---
Instead of collecting the results of a Generator call directly, you can retrieve them via an `Observer` connected to a Generator [*[documentation](https://docs.rs/ghx_proc_gen/latest/ghx_proc_gen/generator/observer/index.html)*].

_The `ProcGenDebugPlugins` use it._

### Grid loop
---
A grid can loop on any axis, for example with `RegularGrid::new_cartesian_2d(8, 8).looping_x()`. The models on one edge then fit with those on the opposite edge [*[documentation](https://docs.rs/ghx_grid/latest/ghx_grid)*]. On a hex grid, the rows can only loop if their number is even.

<div align="center">

![grid_scroll-75](https://github.com/Henauxg/ghx_proc_gen/assets/19689618/98d32780-a4ea-4fe2-87e5-5406dcaa0abf)

</div>

# Cargo features

*Find the list and description in [ghx_proc_gen/Cargo.toml](https://github.com/Henauxg/ghx_proc_gen/blob/main/ghx_proc_gen/Cargo.toml)*

- `models-names` *[default]*: When creating models, you can register a name for them with the `with_name` function. With the feature disabled, the function does nothing. But when enabled, the name of your models will be accessible at runtime (and visible in the debug traces if enabled).
  
- `debug-traces`: Disabled by default, this feature will add traces (using the `tracing` crate) to the core algorithm of the crate. Since some of those logs are on the hot path, the feature should only be enabled in debug. 

  The log level can be configured by the user crates (`tracing::level`, the `LogPlugin` for Bevy, ...).
  
- `bevy`: Disabled by default, enabling it simply derives `Component` on common structs of the crate.
- `reflect`: Disabled by default, enabling it simply derives `Reflect` on common structs of the crate.

# For Bevy users

See the [`bevy_ghx_proc_gen`](https://github.com/Henauxg/ghx_proc_gen/blob/main/bevy_ghx_proc_gen/README.md) crate which uses and exposes `ghx_proc_gen`, as well as additional plugins and utilities dedicated to Bevy.
```sh
cargo add bevy_ghx_proc_gen
```

# Examples
<div align="center">

|                   | Grid coordinate system | Assets            | Engine | Plugins              | Camera |
| ----------------- | ---------------------- | ----------------- | ------ | -------------------- | ------ |
| `Chessboard`      | Cartesian2D            | Unicode           | None   | N/A                  | N/A    |
| `Unicode terrain` | Cartesian2D            | Unicode           | None   | N/A                  | N/A    |
| `Bevy-chessboard` | Cartesian2D            | Procedural meshes | Bevy   | ProcGenSimplePlugins | 3D     |
| `Hex-island`      | Hex3D                  | .glb              | Bevy   | ProcGenDebugPlugins  | 3D     |
| `Pillars`         | Cartesian3D            | .glb              | Bevy   | ProcGenDebugPlugins  | 3D     |
| `Tile-layers`     | Cartesian3D            | .png              | Bevy   | ProcGenDebugPlugins  | 2D     |
| `Canyon`          | Cartesian3D            | .glb              | Bevy   | ProcGenDebugPlugins  | 3D     |

The Bevy examples with the `ProcGenDebugPlugins` start paused. Press Space to run the generation.

In `hex-island`, `pillars` and `canyon`, move the camera with W, A, S and D, go down and up with Q and E, and hold the left Shift to go faster. Hold the right mouse button to look around. These are the keys of a QWERTY keyboard. On another keyboard, use the keys at the same places. On a French keyboard, these are Z, Q, S and D to move, and A and E to go down and up.

*The example videos for `unicode-terrain`, `pillars`, `tile-layers` & `canyon` are slowed down in order to see the generation progress*

</div>


<details>
  <summary>[Command-line] Chessboard example</summary>

```sh
cargo run -p examples --example chessboard
```
Simple standalone example, the same as in the [quickstart](#quickstart) section.

</details>

<details>
  <summary>[Command-line] Unicode terrain example</summary>

```sh
cargo run -p examples --example unicode-terrain
```

Simple standalone example which generates a top-down 2d terrain and displays it in the terminal with unicode characters.

https://github.com/Henauxg/ghx_proc_gen/assets/19689618/6a1108af-e078-4b27-bae1-65c793ef99c1

</details>

<details>
  <summary>[Bevy] Bevy chessboard example</summary>

```sh
cargo run --example bevy-chessboard
```

Simplest Bevy example, the same as in the [bevy quickstart](https://github.com/Henauxg/ghx_proc_gen/blob/main/bevy_ghx_proc_gen/README.md#bevy-quickstart) section.

</details>

<details>
  <summary>[Bevy] Hex island example</summary>

```sh
cargo run --example hex-island
```

This example generates islands on a 3D hex grid with one layer. Each terrain has a socket, and the connections between the sockets put a beach between the land and the sea. The initial cells put the sea on the edge of the map and between the islands, and a mountain with some hills in the middle of each island. The places of the islands are random.

The tiles fall from the sky. Some models have a second asset that moves on its own, such as a boat or the sails of a mill.

<p align="center"><img alt="Islands with beaches, forests and mountains, made of hex tiles" src="https://github.com/Henauxg/ghx_proc_gen/raw/main/docs/assets/hex_island.jpg"></p>

</details>

<details>
  <summary>[Bevy] Pillars example</summary>

```sh
cargo run --example pillars
```

This example generates multiple pillars of varying sizes in an empty room. Its `rules` are really simple with only 4 models: a void block, a pillar base, a pillar core and a pillar top.

https://github.com/Henauxg/ghx_proc_gen/assets/19689618/7beaa23c-df88-47ca-b1e6-8dcfc579ede2

</details>

<details>
  <summary>[Bevy] Tile-layers example</summary>

```sh
cargo run --example tile-layers
```

This example uses Bevy with a 2d Camera but generates a top-down tilemap by combining multiple z-layers, so the grid and rules used are still 3d.

https://github.com/Henauxg/ghx_proc_gen/assets/19689618/3efe7b78-3c13-4100-999d-af07c94f5a4d

</details>

<details>
  <summary>[Bevy] Canyon example</summary>

```sh
cargo run --example canyon
```

This example generates a canyon-like terrain with some animated windmills.

https://github.com/Henauxg/ghx_proc_gen/assets/19689618/25cbc758-3f1f-4e61-b6ed-bcf571e229af

</details>


# Misc

#### Rules-writing tips:
 - Start simple, then add complexity (new models, sockets and connections) iteratively. Adding one model can have a huge influence on the generation results, and may require weights tweaks.
 - Don't hesitate to define as many sockets as needed. Sockets only exist before the `Rules` are fully created, and are optimized away after.
 - Changing the Cell selection heuristic may drastically change the generated results.
 - On square grids, diagonals constraints are harder and need intermediary models.
 - There is often more than one way to achieve a particular result, and WFC/Model Synthesis shines when combined with other tools & effects. In particular you might find it useful to do some post-processing on the generated results (adding supports, combining models, ...).
  
#### Limitations:
- Generation size can quickly become an issue. For now, when the generator encounters an error (a contradiction between the rules and the state of a cell), the generation restarts from the beginning. 
  
  There are some ways to lessen this problem, such as backtracking during the generation and/or modifying in parts. See [Model Synthesis and Modifying in Blocks](https://www.boristhebrave.com/2021/10/26/model-synthesis-and-modifying-in-blocks/) by BorisTheBrave or [Ph.D. Dissertation, University of North Carolina at Chapel Hill, 2009](https://paulmerrell.org/wp-content/uploads/2021/06/thesis.pdf) by P. Merrell.

#### Why "ghx" ?
- It serves as a namespace to avoid picking cargo names such as `proc_gen` or `bevy_proc_gen`

# Credits

Thanks to:
- Paul Merrell for the [Model Synthesis](https://paulmerrell.org/model-synthesis/) algorithm & implementation
- Maxim Gumin for the [Wave Function Collapse](https://github.com/mxgmn/WaveFunctionCollapse) algorithm & implementation
- BorisTheBrave for his C# library [DeBroglie](https://github.com/BorisTheBrave/DeBroglie) and the article series on his [website](https://www.boristhebrave.com/)

# License

### Code

ghx-proc-gen is free and open source. All code in this repository is dual-licensed under either:

* MIT License ([LICENSE-MIT](https://github.com/Henauxg/ghx_proc_gen/blob/main/LICENSE-MIT) or [http://opensource.org/licenses/MIT](http://opensource.org/licenses/MIT))
* Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/Henauxg/ghx_proc_gen/blob/main/LICENSE-APACHE) or [http://www.apache.org/licenses/LICENSE-2.0](http://www.apache.org/licenses/LICENSE-2.0))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

### Assets

- Assets of the [`hex-island`](https://github.com/Henauxg/ghx_proc_gen/tree/main/bevy_examples/assets/hex_island) example were made for this example by Gilles Henaux, and are available under [CC-BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The Blender script that makes them, [make_models.py](https://github.com/Henauxg/ghx_proc_gen/blob/main/bevy_examples/assets/hex_island/make_models.py), has the licenses of the code
- Assets of the [`pillars`](https://github.com/Henauxg/ghx_proc_gen/tree/main/bevy_examples/assets/pillars) and [`canyon`](https://github.com/Henauxg/ghx_proc_gen/tree/main/bevy_examples/assets/canyon) examples were made for these examples by Gilles Henaux, and are available under [CC-BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
- Assets in the [`tile-layers`](https://github.com/Henauxg/ghx_proc_gen/tree/main/bevy_examples/assets/tile_layers) example are "16x16 Game Assets" by George Bailey available on [OpenGameArt](https://opengameart.org/content/16x16-game-assets) under [CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/)
