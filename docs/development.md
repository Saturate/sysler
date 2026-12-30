# Working on Sysler

Rules for contributors, human or not, are in [AGENTS.md](../AGENTS.md).

## Develop

The tests need the database from [Running Sysler](running.md). Each one gets its own empty copy. The check against the real sign-in server also needs `rauthy`, so it runs on request:

```
cargo test -p server --test local_rauthy -- --ignored
```

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check
```

## Languages

The English text is in the code, marked with [Lingui](https://lingui.dev). `web/src/words/` has a file per language. `pnpm --dir web words` updates them after a text changed, and the build stops when a translation is missing.

To add a language:

1. Add it to `Language` in `crates/server/src/language.rs`, with the words of the reminders. Then update `crates/server/openapi.json`.
2. Add it to `web/lingui.config.ts` and `web/src/look/language.ts`, and run `pnpm --dir web words`.
3. Translate `web/src/words/<language>.po`. Add a test like `web/src/words/danish.test.ts` for its dates and repeats.

Quick add understands languages of its own, in `crates/domain/src/quick_add/`. Explanations from the server, such as why an action was refused, are English: the app shows its own words for them.

## Releases

A change people will notice comes with a changeset, made with `changesetter add`. Pushing to `main` opens or updates the "Version Packages" pull request, and merging that one makes the version: the changelog, a tag, a GitHub release and both images, `ghcr.io/saturate/sysler-server` and `ghcr.io/saturate/sysler-web`.

The server and the app always have the same version. The published app signs in at the address in the repo's `SYSLER_ISSUER` variable, so build your own for another sign-in server.
