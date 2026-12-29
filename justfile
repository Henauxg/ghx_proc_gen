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
