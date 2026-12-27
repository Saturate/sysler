# Sysler

A planner for a household: your own tasks, and the ones you share. "Sysler" is Danish for chores.

The server is headless, with a REST API and MCP. Every client is optional and uses the same public API. Projects are private until you share them.

Status: early. Projects and tasks work over REST. There is no sign-in yet, so only development builds let you in.

## Run

```
cp .env.example .env
docker compose up -d --wait postgres
set -a; . ./.env; set +a
cargo run -p server
```

It listens on `127.0.0.1:8080`. Set `LISTEN_ADDRESS` to change that. The API is described at `/openapi.json`.

## Develop

The tests need the database above. Each one gets its own empty copy.

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check
```

Rules for contributors, human or not, are in `AGENTS.md`.
