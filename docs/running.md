# Running Sysler

How to start it, build the images, connect a sign-in server and move the data.

## Run

```
sed -e "s/^CALENDAR_KEY=.*/CALENDAR_KEY=$(openssl rand -hex 32)/" \
    -e "s/^PUSH_KEY=.*/PUSH_KEY=$(openssl rand -hex 32)/" .env.example > .env
docker compose up -d --wait postgres
docker compose up -d rauthy ntfy
set -a; . ./.env; set +a
cargo run -p server
```

It listens on `127.0.0.1:8445`, set by `LISTEN_ADDRESS`. The API is described at `/openapi.json`.

## Web app

Optional. Today, Week, Month, a board per project, search and settings, also without a connection: changes are sent once you are back online. With the server running:

```
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli@0.2.131
pnpm --dir web install
pnpm --dir web dev
```

The app runs the server's own rules in the browser, built from `crates/browser`.

Open http://localhost:5173. Opening it offline, installing it and getting reminders need the built app: `pnpm --dir web build && pnpm --dir web preview`. `SYSLER_ISSUER` and `SYSLER_CLIENT_ID` choose the sign-in server when building.

Everyone picks their own theme in Settings, and it follows them to their other devices. `SYSLER_THEME` (`freesia` or `clementine`) sets the one for everybody else when building, and is `freesia` if left out.

The app speaks the language of the device, English or Danish, until a person picks one in Settings. Their choice follows them to their other devices, and reminders come in it too. Another program can set it with `PATCH /v1/me` and `{"language": "da"}`.

The app expects the API on its own address. Whatever serves it should also send `frame-ancestors 'none'`, which a page cannot set for itself, and let `/worker.js` be checked for changes every time (`Cache-Control: no-cache`), or people keep an old version of the app.

Chrome and Edge offer to install it from the address bar or their menu. On an iPhone, tap Share and then Add to Home Screen in Safari: reminders only work from there.

## Images

One for the server and one for the web app. The server works without the other.

```
docker build -f images/Dockerfile --target server -t sysler-server .
docker build -f images/Dockerfile --target web -t sysler-web \
  --build-arg SYSLER_ISSUER=http://localhost:8444/auth/v1/ .
```

The address of the sign-in server is built into the app, so a different one needs a new build. `SYSLER_CLIENT_ID` and `SYSLER_THEME` work the same way.

Both listen on port 8080 and run without root on a read-only disk. The web app needs a writable `/tmp`. Put them on one address over HTTPS: `/v1/`, `/dav/`, `/mcp` and `/.well-known/` go to the server, the rest to the app. `images/gateway.conf` does this for the tests.

The server changes the database when it starts, and an older version may not work afterwards. Take a backup before you update.

Calendar apps use the methods `PROPFIND`, `PROPPATCH` and `REPORT` on `/dav/`. A firewall in front of Sysler has to let them through there.

## Sign in

People never have a password in Sysler. The only ones it makes are for [calendar apps](api.md#calendar-apps), and it keeps a hash of those. Every other request needs an access token from a sign-in server listed in `TRUSTED_ISSUERS`, with the permission for what it does:

- `sysler:read`: see your projects and tasks
- `sysler:write`: change projects, boards and tasks
- `sysler:share`: add and remove project members, change their roles, and show a calendar to others
- `sysler:calendar`: see and change calendars

A permission never gives more than your role in a project does: only an owner can share it. You can share a project with anyone who has signed in once.

### Your own sign-in server

Only Rauthy has been tried. Another OpenID Connect server needs:

- A discovery document at `/.well-known/openid-configuration`.
- Access tokens that are signed JWTs of the type `at+jwt` ([RFC 9068](https://www.rfc-editor.org/rfc/rfc9068)), with a key ID. Some servers send plain `JWT` or tokens that cannot be read unless you change a setting, and Sysler refuses those.
- The four permissions above as scopes, listed in the token's `scope` with spaces between.
- An audience in the token. List it with the issuer in `TRUSTED_ISSUERS`.
- For the web app: a public client with PKCE that gets a refresh token without asking for `offline_access`, and that may be called from the app's address (CORS).
- For Claude: see [below](#claude-and-other-assistants).

### When somebody leaves

Blocking a person at the sign-in server ends their access through the app, the API and assistants. Sysler is not told, so a calendar app they set up and their reminders keep working. Remove them from the projects you share as well: that ends both for those projects at once.

### Names and pictures

People are called what the sign-in server calls them. Anyone can pick another name with `PUT /v1/me/name` or under Settings.

Their picture comes from the sign-in server too, looked up about once an hour when an app with the `profile` permission is used. It has to be WebP, PNG or JPEG, at most 512 KB, and at the same address as the sign-in server. Everyone with an account can see it. In Rauthy, people upload one on their account page.

### The local Rauthy

The `rauthy` container is for local use only. Its people, passwords and client secrets are test values in `rauthy/`, and recreating it gives everyone a new ID. To get a token:

```
curl -s http://localhost:8444/auth/v1/oidc/token \
  -d grant_type=password -d client_id=sysler-dev \
  -d client_secret="$(jq -r '.[] | select(.id == "sysler-dev").secret.Plain' rauthy/clients.json)" \
  -d username=allan@example.test -d password=local-Only-password-1 | jq -r .access_token
```

## Claude and other assistants

`MCP_URL` is the address they connect to, ending in `/mcp`. The sign-in server must let clients register themselves, and give them tokens with that exact address as audience, as `compose.yaml` does for the local Rauthy. A token for the REST API is refused at `/mcp`, and the other way around.

With Rauthy, Claude can read and change tasks from the start. To let it share projects or use calendars too, open the link "transmission of my data" on the sign-in page and tick `sysler:share` or `sysler:calendar`. To allow more later, sign in again. To allow less, sign out of Rauthy first.

## Export and import

`server export` writes everything to one JSON file: people, projects, tasks, history and which reminders were sent. `server import` reads it into an empty database and refuses any other. Both need only `DATABASE_URL`.

```
(umask 077; server export > sysler.json)
server import < sysler.json
```

- The file holds every private project and everyone's email address, so store it like a password.
- Calendars, reminder topics and devices are left out because they are secrets. After an import, add calendars again, turn on reminders on each device, and subscribe to your new topic in the ntfy app.
- Import before anyone signs in to the new server, because a sign-in already creates a person.
- Apps get a full new copy after an import. Changes made after the export are gone.

`GET /v1/export` lets a person download what they can see: their projects, tasks, history and the names of their own calendars. It cannot be imported.
