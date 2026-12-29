# Sysler

A planner for your own tasks and the ones you share: at home, at work, or anywhere else. "Sysler" is Danish for chores.

The server is headless, with a REST API and MCP. Every client is optional and uses the same public API. Projects are private until you share them.

Status: early. Sign-in, sharing, boards, search, sync, reminders and calendars work over REST, from Claude Code and in the web app.

There is no licence yet: you can read the code, but all rights are reserved, so please don't use, copy or sell it.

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

Optional. Today, Week, a board per project, search and settings, also without a connection: changes are sent once you are back online. With the server running:

```
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli@0.2.131
pnpm --dir web install
pnpm --dir web dev
```

The app runs the server's own rules in the browser, built from `crates/browser`.

Open http://localhost:5173. Opening it offline, installing it and getting reminders need the built app: `pnpm --dir web build && pnpm --dir web preview`. `SYSLER_ISSUER` and `SYSLER_CLIENT_ID` choose the sign-in server when building.

Everyone picks their own theme in Settings, and it follows them to their other devices. `SYSLER_THEME` (`freesia` or `clementine`) sets the one for everybody else when building, and is `freesia` if left out.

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

Both listen on port 8080 and run without root on a read-only disk. The web app needs a writable `/tmp`. Put them on one address over HTTPS: `/v1/`, `/mcp` and `/.well-known/` go to the server, the rest to the app. `images/gateway.conf` does this for the tests.

The server changes the database when it starts, and an older version may not work afterwards. Take a backup before you update.

## Releases

A change people will notice comes with a changeset, made with `changesetter add`. Pushing to `main` opens or updates the "Version Packages" pull request, and merging that one makes the version: the changelog, a tag, a GitHub release and both images, `ghcr.io/saturate/sysler-server` and `ghcr.io/saturate/sysler-web`.

The server and the app always have the same version. The published app signs in at the address in the repo's `SYSLER_ISSUER` variable, so build your own for another sign-in server.

## Sign in

Sysler stores no passwords. Every request needs an access token from a sign-in server listed in `TRUSTED_ISSUERS`, with the permission for what it does:

- `sysler:read`: see your projects and tasks
- `sysler:write`: change projects, boards and tasks
- `sysler:share`: add and remove project members, change their roles, and show a calendar to others
- `sysler:calendar`: see and change calendars

A permission never gives more than your role in a project does: only an owner can share it. You can share a project with anyone who has signed in once.

The `rauthy` container is for local use only. Its people, passwords and client secrets are test values in `rauthy/`, and recreating it gives everyone a new ID. To get a token:

```
curl -s http://localhost:8444/auth/v1/oidc/token \
  -d grant_type=password -d client_id=sysler-dev \
  -d client_secret="$(jq -r '.[] | select(.id == "sysler-dev").secret.Plain' rauthy/clients.json)" \
  -d username=allan@example.test -d password=local-Only-password-1 | jq -r .access_token
```

## Use it from Claude

`MCP_URL` is the address Claude connects to, ending in `/mcp`. The sign-in server must allow that exact address for clients that register themselves, as `compose.yaml` does for the local one.

```
claude mcp add --transport http sysler http://localhost:8445/mcp
claude mcp login sysler
```

Claude can always read and change tasks. To let it share projects or use calendars too, open the link "transmission of my data" on the sign-in page and tick `sysler:share` or `sysler:calendar`. To allow more later, sign in again. To allow less, sign out of the sign-in server first.

Claude acts as the person who signs in. A token for the REST API is refused at `/mcp`, and the other way around. `delete_task` puts a task in the trash, where it stays for 30 days.

## Sync

`GET /v1/projects` lists what you can see. `GET /v1/projects/{project}/sync` gives a full copy and a `sequence`. Send that number back as `?after=` to get only what changed: `tasks` holds the new state of each changed task, and `removed` the IDs that are no longer in that project.

- `is_snapshot` is true when the reply replaces everything you had for that project.
- Delete your copy of a project that is no longer in the list.
- Hide tasks that were trashed more than 30 days ago.

## Boards

Each project is one board with its own columns and labels. A task's `placement` holds its column and a `rank`. Ranks sort as plain text, so to drop a card between `a` and `b`, give it `am`.

A board can have a done column (`set_done_column`). A card dragged into it is completed, and one dragged out is open again. Completing a task from anywhere moves its card there.

Removing a column, a label or a member does not touch the tasks. Ignore a column, label or assignee that the project no longer has.

## Reminders

The server sends reminders through [ntfy](https://ntfy.sh), to the web app on your devices, or both, whether or not a client is open. `GET /v1/me/reminders`, or asking Claude, shows where yours go. Each device and ntfy gets a reminder once.

**ntfy:** set `NTFY_URL` to the ntfy server, and `NTFY_TOKEN` if it needs one. The ntfy server sees task titles, project names and due dates. Everyone has a private topic: add the server and topic in the ntfy app. Anyone who knows a topic can read its reminders, so keep it to yourself. `PATCH /v1/me/reminders` with `{"ntfy": false}` turns it off for you.

**The web app:** set `PUSH_KEY`, from `openssl rand -hex 32`, and `PUSH_CONTACT`, an `https://` or `mailto:` address where a push service can reach whoever runs the server. Google, Mozilla, Microsoft and Apple get to see that address, so the address of the site is a good choice. They carry the reminders to their browsers but cannot read them. The server sends to these four and nobody else. Browsers allow this over HTTPS or on `localhost` only. If `PUSH_KEY` changes, a device gets reminders again once the app has been opened on it.

`PUT /v1/me/devices` takes the `endpoint` and `keys` of a browser's push subscription, and the `key` to subscribe with is under `app` in `GET /v1/me/reminders`. The address of a device is encrypted, never shown again, and removed when you sign out there or the push service says the device is gone.

- `set_reminder` takes `minutes_before`, and `nag_every_minutes` to repeat until the task is done. A task without a time counts as due at 09:00, or the time its project has chosen (`set_whole_day_reminder_time`).
- Assignees are reminded. For a task without any, the project decides (`set_unassigned_reminders`): `everyone` except viewers (the default), `whoever_set_it`, or `nobody`. If whoever set it has left the project, everyone is reminded.
- Only a project's owners can change these two settings.
- Completing, deleting or moving the task cancels the reminder.
- If the server, ntfy or a push service was down, one reminder is sent afterwards, marked late.

## Quick add

`POST /v1/quick-add` turns a line of Danish or English into a proposal for a task. It saves nothing: show the proposal, then send it as ordinary actions.

```
{"text": "take out bins every monday 8:00 #home", "zone": "Europe/Copenhagen", "project": "<id>"}
```

- Dates: `tomorrow`, `on friday`, `in 3 days`, `31 january`, `d. 24/12`, `om en uge`. Times: `8:00`, `at 8`, `8pm`, `kl. 8.30`.
- Repeats: `every other tuesday`, `every 3 months after completion`, `hver mandag og torsdag`, `den 1. i hver måned`.
- `#label`, and `!high`, `!low` or `!høj`, `!lav`. A label has an `id` when the project has one by that name.
- Anything else stays in the title, and `understood` lists the words that were used.

## Calendars

Add the private read-only link that Outlook.com or Fastmail gives you with `POST /v1/calendars`. A calendar is yours alone until you turn on `shared`, and then everyone with an account can see it. Only you can change or remove it.

Anyone who has the link can read the calendar, so the server encrypts it with `CALENDAR_KEY` and never shows it again. If you lose the key, add the links again. If a link leaks, reset it where the calendar lives. A link you give to Claude stays in that conversation, so add it over REST if you would rather not share it.

Each calendar is fetched when you add it and then every 15 minutes, over HTTPS only and never from an address inside your network. `updated_at` says how old the copy is. When a fetch fails, the last good copy stays and `problem` says why: `link_not_accepted`, for example, usually means the link was reset.

`GET /v1/events?from=2027-01-01&to=2027-01-31&zone=Europe/Copenhagen` lists events for up to a year. `GET /v1/today?zone=Europe/Copenhagen` puts overdue tasks, tasks due and events in one reply. It has the tasks assigned to you or to nobody, and `date` asks for another day.

- `ends` is the last day of a whole-day event, not the day after.
- In a calendar you share, others see that an event marked private is there, without its title or place.
- `incomplete` lists calendars that could not be shown in full, for example because they have not been fetched yet.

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

## Develop

The tests need the database above. Each one gets its own empty copy. The check against the real sign-in server also needs `rauthy`, so it runs on request:

```
cargo test -p server --test local_rauthy -- --ignored
```

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check
```

Rules for contributors, human or not, are in `AGENTS.md`.

## Credits

- The flower in the Freesia theme is figure 35 in volume 2 of Nicholson's Illustrated Dictionary of Gardening (1884), from the [University of California scan](https://archive.org/details/illustrateddicti02nichiala), which is marked not in copyright.
- Cormorant Garamond, Alegreya Sans and Geist are used under the SIL Open Font License. The licences are next to the fonts in `web/src/look/fonts/`.
