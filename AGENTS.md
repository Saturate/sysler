# Working on Sysler

## Layout

- `crates/domain/`: actions, permissions, repeat rules. No I/O, no clock, no randomness: the caller passes in time and IDs.
- `crates/browser/`: `domain` compiled for the web app, and nothing else. No rules of its own.
- `crates/server/`: REST, MCP, reminders, calendars and database.
- `.github/`, `release/`, `.changeset/`: tests on every push, and versions made with changesetter.
- `docs/`, `FEATURES.md`: for people. A change to what Sysler can do changes `FEATURES.md` too.
- `images/`: container images of the server and the web app, and a setup to test them with.
- `migrations/`: database changes. Never edit one that has been released.
- `.sqlx/`: saved query checks, so the server builds without a database.
- `rauthy/`: test people and clients for the local sign-in server. Never put real ones here.
- `web/`: optional web app that uses only the public API. Its types come from `crates/server/openapi.json`.

## Design rules

- Data changes only through actions. REST, MCP and offline clients submit the same ones. Calendars, and a person's own settings (name, theme, language, where they get reminders), are the exception: actions are kept forever, and a calendar link or the address of a device must be removable. A theme belongs to no project.
- The client creates action IDs and item IDs. An action ID is applied once, and a repeat returns the first result.
- Permissions are checked in `domain`, so REST and MCP cannot differ.
- A project the caller cannot see looks the same as one that does not exist.
- The server must work with no web client deployed.
- An action has one JSON form, used by the API and stored in the database. Changing it means old rows must still be readable.
- Reads go through `State::viewed_by`, so the domain decides what a person can see.

## Code

- No code comments. Use types, names and tests. A hack gets a ticket and a one-line TODO naming it.
- IDs are newtypes. No `unwrap`, `expect` or `panic!` outside tests; clippy enforces it.
- TypeScript is strict, with no casts and no `any`.
- Text people see in `web/` is marked for translation, and `web/src/words/da.po` has it in Danish.
- Write the test first for repeats, sync and permissions. Name a test after the behaviour it protects.

## Before each commit

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check
```

After changing `web/`:

```
pnpm --dir web check
pnpm --dir web e2e
```

The second one signs in through the local Rauthy, in Chromium and WebKit, with its own database.

After changing `images/`, build both as `docs/running.md` shows and run `SYSLER_IMAGES=yes pnpm --dir web exec playwright test`.

After changing the API, run `cargo run -p server openapi > crates/server/openapi.json`.

After a rule in `domain` was meant to change, run `RETELL=1 cargo test -p browser` and read what changed in `crates/browser/tests/story_ending.json`.

After changing a query or a migration, run `cargo sqlx prepare --workspace` and commit `.sqlx/`.

A change people will notice needs a changeset: `changesetter add --package sysler`. Never change the version by hand.

Use Conventional Commits, one concern per commit. No Claude links or session trailers.

## Ask first

- New dependencies
- Changes to stored action formats
- Creating a remote, pushing or deploying

## Never

- Commit secrets, or log tokens, ntfy topics, device addresses or calendar URLs
- Write to a user's calendar in v1
