# Sysler

A planner for a household: your own tasks, and the ones you share. "Sysler" is Danish for chores.

The server is headless, with a REST API and MCP. Every client is optional and uses the same public API. Projects are private until you share them.

Status: early. Only the rules in `crates/domain` are being built. There is nothing to run yet.

## Develop

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check
```

Rules for contributors, human or not, are in `AGENTS.md`.
