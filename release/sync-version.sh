#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo update --workspace
version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "server").version')
described=$(jq --arg version "$version" '.info.version = $version' crates/server/openapi.json)
printf '%s\n' "$described" > crates/server/openapi.json
