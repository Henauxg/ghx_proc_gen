# ghx_proc_gen

Before anything else, read @docs/standards/develop.md and follow it.
If `docs/standards/` is missing, first run `git submodule update --init dev-standards`, then `just install-dev-standards`.

The Rust standard is in `docs/standards/rust/README.md`.

This repository is a Cargo workspace with two published crates and two crates of examples:

- `ghx_proc_gen`: the generator. It only depends on Bevy if the feature `bevy` or `reflect` is on.
- `bevy_ghx_proc_gen`: the Bevy plugins. It exports `ghx_proc_gen`.
- `examples`: examples that print to the terminal.
- `bevy_examples`: examples that open a window. All of them except `bevy-chessboard` start paused. Press Space to run the generation.

While you work on `ghx_proc_gen`, run `just test-crate ghx_proc_gen`. It only tests this crate, but it builds a part of Bevy, because it turns on every feature. `just check` also builds the Bevy plugins and their examples, and checks the Python code in `bevy_examples/assets`, which needs [uv](https://docs.astral.sh/uv/). Run it before you ask for a merge.

`ghx_proc_gen/tests/square_generation.rs` compares the output of fixed seeds with stored files. If a change of the output is intended, run this test with `UPDATE_SNAPSHOTS=1`, then read the difference before you commit it.
