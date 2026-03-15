# AGENTS.md

## Purpose

Rusted-tools is a Rust MCP proxy server. It manages local stdio-based MCP servers and remote HTTP/SSE MCP endpoints, then exposes them through a single HTTP API.

## What To Optimize For

- Keep changes small, targeted, and easy to review.
- Fix behavior at the source module instead of layering workarounds across the codebase.
- Preserve existing structure unless a refactor is clearly justified by the task.
- Update docs or config examples in the same change when public behavior changes.

## Code Map

- `src/api/`: HTTP handlers, route wiring, SSE support.
- `src/endpoint/`: lifecycle management for local and remote endpoints.
- `src/mcp/`: MCP client, bridge, runtime, shared protocol logic.
- `src/routing/`: path routing and tool filtering.
- `src/config/`: configuration parsing and types.
- `tests/`: integration coverage.
- `examples/`: representative config files.

## Change Guidelines

- Do not edit generated artifacts in `target/` or `doc/` unless explicitly asked.
- Prefer the existing crates and standard library over adding new dependencies.
- Add or update tests when changing routing, config parsing, endpoint lifecycle behavior, or API-visible behavior.
- Keep documentation examples aligned with actual defaults and supported config fields.

## Validation

Run the smallest relevant set first, then widen if the change touches shared code.

```bash
cargo fmt
cargo test
cargo test --test integration_test
cargo clippy
```

For manual verification:

```bash
cargo run -- --config config.toml
```

## Repo Facts

- Main configuration files: `config.toml`, `config.toml.example`, `examples/*.toml`.
- High-risk regression areas: request routing, endpoint startup/shutdown, config loading, and tool execution paths.
- If CLI flags, config structure, HTTP routes, or lifecycle semantics change, update `README.md` and the relevant example config files.
