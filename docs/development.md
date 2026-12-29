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

## Releases

A change people will notice comes with a changeset, made with `changesetter add`. Pushing to `main` opens or updates the "Version Packages" pull request, and merging that one makes the version: the changelog, a tag, a GitHub release and both images, `ghcr.io/saturate/sysler-server` and `ghcr.io/saturate/sysler-web`.

The server and the app always have the same version. The published app signs in at the address in the repo's `SYSLER_ISSUER` variable, so build your own for another sign-in server.
