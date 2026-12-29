# If this file is missing, run `git submodule update --init dev-standards`.
import 'dev-standards/standards/just/rust.just'

# Lists the recipes.
default:
    @just --list

# Runs the tests, one crate at a time. `bevy_examples` links Bevy dynamically, and on Windows the
# doctests of the other crates cannot find its library if they are built together.
test: (test-crate "ghx_proc_gen") (test-crate "bevy_ghx_proc_gen")
