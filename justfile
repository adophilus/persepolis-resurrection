default:
  @just --list

build:
  cargo build

run:
  cargo run

check:
  cargo fmt --all -- --check
  cargo clippy --all-targets -- -D warnings

fmt:
  cargo fmt --all

test:
  cargo test
