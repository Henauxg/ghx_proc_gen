# If this file is missing, run `git submodule update --init dev-standards`.
import 'dev-standards/standards/just/rust.just'
import 'dev-standards/standards/just/python.just'

python_code := "bevy_examples/assets"

# Lists the recipes.
default:
    @just --list

# Runs every check.
check: check-rust check-python

# Formats the code.
fmt: fmt-rust fmt-python

# Checks a finished branch again once it holds the newer default branch.
check-merge: fmt-check clippy check-python

# `bevy_examples` links Bevy dynamically, and on Windows the doctests of the other crates cannot find
# its library if they are built together.

# Runs the tests, one crate at a time.
test: (test-crate "ghx_proc_gen") (test-crate "bevy_ghx_proc_gen") test-examples

# Without optimizations, Bevy has too many symbols for one dynamic library on Windows. So this uses the
# development profile, as `cargo run --example` does. `just test-crate bevy_examples` does not work on
# Windows for the same reason.

# Runs the tests of the Bevy examples.
test-examples: says-without-sccache
    cargo test -q -p bevy_examples --lib --examples --profile dev --locked
