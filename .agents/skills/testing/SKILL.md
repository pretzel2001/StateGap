---
name: testing
description: Testing strategy for unit tests, fixture-based tests, and Docker integration tests.
---

# Testing Strategy

- Keep `compose` and `compare` modules pure Rust so they run without Docker.
- Place YAML fixtures in `tests/fixtures/compose/` and expected JSON/snapshots in `tests/fixtures/expected/`.
- Unit and fixture tests (`tests/compose_parser.rs`, `tests/comparison.rs`) must run unconditionally in `cargo test`.
- Docker integration tests (`tests/docker_integration.rs`) should check Docker availability at runtime and skip cleanly if Docker is unavailable or not enabled (e.g., via `STATEGAP_DOCKER_TESTS=1` or live daemon ping).
