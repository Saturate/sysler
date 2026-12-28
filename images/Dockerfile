FROM rust:1.97-slim-trixie AS rust
ARG BUILD_JOBS=default
ENV CARGO_BUILD_JOBS=$BUILD_JOBS SQLX_OFFLINE=true
WORKDIR /sysler

FROM rust AS server-build
COPY .cargo .cargo
COPY .sqlx .sqlx
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY migrations migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/sysler/target \
    cargo build --locked --release --package server && cp target/release/server /server

FROM rust AS rules-build
RUN rustup target add wasm32-unknown-unknown
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo install --locked --root /usr/local wasm-bindgen-cli@0.2.131
COPY .cargo .cargo
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY web/build-rules.sh web/
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/sysler/target,id=rules \
    web/build-rules.sh

FROM node:24-trixie-slim AS web-build
ARG SYSLER_ISSUER
ARG SYSLER_CLIENT_ID=sysler-web
ARG SYSLER_THEME=freesia
WORKDIR /sysler/web
RUN corepack enable
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY crates/server/openapi.json ../crates/server/
COPY web .
COPY --from=rules-build /sysler/web/src/rules/built src/rules/built
RUN test -n "$SYSLER_ISSUER" || { echo "set SYSLER_ISSUER to the address of the sign-in server" >&2; exit 1; }
RUN pnpm types && pnpm exec vite build

FROM nginxinc/nginx-unprivileged:stable-alpine-slim AS web
COPY images/web.conf /etc/nginx/conf.d/default.conf
COPY --from=web-build /sysler/web/dist /usr/share/nginx/html

FROM gcr.io/distroless/cc-debian13:nonroot AS server
COPY --from=server-build /server /server
ENV LISTEN_ADDRESS=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/server"]
