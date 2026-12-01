default:
  @just --list

build:
  nix develop -c cargo build

run:
  nix develop -c cargo run

check:
  nix develop -c cargo fmt --all -- --check
  nix develop -c cargo clippy --all-targets -- -D warnings

fmt:
  nix develop -c cargo fmt --all

test:
  nix develop -c cargo test
