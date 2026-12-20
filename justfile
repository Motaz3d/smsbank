# List available recipes
default:
    @just --list

# Create the database and demo accounts
seed:
    cargo run -- seed

# Run the HTTP server (webhook + REST API)
run:
    cargo run -- serve

# Run all tests
test:
    cargo test --all-targets

# Format the code
fmt:
    cargo fmt --all

# Lint (fails on warnings)
lint:
    cargo clippy --all-targets -- -D warnings

# Simulate one SMS: just simulate +250700000001 "BAL 1234"
simulate from text:
    cargo run -- simulate --from {{from}} --text "{{text}}"
