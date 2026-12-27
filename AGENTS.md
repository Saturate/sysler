# Working on Sysler

## Layout

- `crates/domain/`: actions, permissions, repeat rules. No I/O, no clock, no randomness: the caller passes in time and IDs.
- `crates/server/` (planned): REST, MCP, database, reminders, calendars.
- `web/` (planned): optional web app that uses only the public API.

## Design rules

- Data changes only through actions. REST, MCP and offline clients submit the same ones.
- The client creates action IDs and item IDs. An action ID is applied once, and a repeat returns the first result.
- Permissions are checked in `domain`, so REST and MCP cannot differ.
- A project the caller cannot see looks the same as one that does not exist.
- The server must work with no web client deployed.

## Code

- No code comments. Use types, names and tests. A hack gets a ticket and a one-line TODO naming it.
- IDs are newtypes. No `unwrap`, `expect` or `panic!` outside tests; clippy enforces it.
- TypeScript is strict, with no casts and no `any`.
- Write the test first for repeats, sync and permissions. Name a test after the behaviour it protects.

## Before each commit

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check
```

Use Conventional Commits, one concern per commit. No Claude links or session trailers.

## Ask first

- New dependencies
- Changes to stored action formats
- Creating a remote, pushing or deploying

## Never

- Commit secrets, or log tokens or calendar URLs
- Write to a user's calendar in v1
