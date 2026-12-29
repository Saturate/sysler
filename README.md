<p align="center">
  <img src="web/public/icon.svg" alt="" width="112" height="112">
</p>

<h1 align="center">Sysler</h1>

<p align="center">
  <em>Danish for chores.</em>
</p>

<p align="center">
  A self-hosted planner for your own tasks and the ones you share, next to your calendars.<br>
  Use it from the web, from Claude or over REST.
</p>

<p align="center">
  <img src="docs/pictures/today-freesia.png" alt="Today in the Freesia theme: three tasks, and the day's calendar in front of a drawing of a freesia" width="820">
</p>

---

## What's inside

| | |
|---|---|
| **Projects** | Private until you share them, with owners, editors and viewers |
| **Views** | Today, week, month, and a board per project. Drag tasks between days and columns |
| **Repeats** | "Every other Tuesday", "the last day of the month", or "3 months after I last did it" |
| **Reminders** | Sent by the server to your phone, computer or [ntfy](https://ntfy.sh), also with every app closed. They can nag until it's done |
| **Calendars** | Your Outlook.com and Fastmail events beside your tasks, read-only |
| **Quick add** | "take out bins every monday 8:00 #home", in English or Danish |
| **Offline** | The web app installs on phones and computers, and works without a connection |
| **AI assistants** | [MCP](https://modelcontextprotocol.io) server. The assistant signs in as you, with the permissions you gave it |
| **Sign-in** | Your own OpenID Connect server. People never have a password in Sysler |
| **Your data** | Trash, undo, a full history, and everything in one JSON file |

<p align="center">
  <img src="docs/pictures/board-clementine.png" alt="A board in the dark Clementine theme, with initials showing who does each task" width="410">
  <img src="docs/pictures/month-clementine.png" alt="A month in the light Clementine theme, with tasks and events" width="410">
</p>

## Why another planner?

There are good ones already, and one of them may suit you better. I wanted these five together, and didn't find them in one place:

1. Sign in with my own sign-in server.
2. Private projects and shared ones in the same app.
3. Our calendars from Outlook.com and Fastmail next to the tasks.
4. A web app that works without a connection.
5. An AI assistant that can do what I can, and no more.

So the server comes first and the app is optional. The web app, Claude and your own scripts use the same rules, and can't do anything the API doesn't allow.

## Alternatives

| | Pick it for |
|---|---|
| [Vikunja](https://vikunja.io) | The most complete one you can host yourself: Gantt, CalDAV, comments, attachments, many importers |
| [Super Productivity](https://super-productivity.com) | Planning your own working day: time tracking and estimates |
| [Donetick](https://donetick.com) | Household chores that take turns, with Home Assistant |
| [Open Sunsama](https://opensunsama.com) | Time blocking with two-way calendar sync, for one person |
| [Plainspace](https://github.com/super-productivity/plainspace) | Simple shared lists |
| [Todoist](https://www.todoist.com) | Not hosting anything yourself |

**[FEATURES.md](FEATURES.md)** compares them feature by feature, and shows what Sysler doesn't do.

## Quick start

You need Docker and [Rust](https://rustup.rs). This starts the server with a database, a local sign-in server and ntfy, with test people in it:

```bash
git clone https://github.com/Saturate/sysler.git
cd sysler
sed -e "s/^CALENDAR_KEY=.*/CALENDAR_KEY=$(openssl rand -hex 32)/" \
    -e "s/^PUSH_KEY=.*/PUSH_KEY=$(openssl rand -hex 32)/" .env.example > .env
docker compose up -d --wait postgres
docker compose up -d rauthy ntfy
set -a; . ./.env; set +a
cargo run -p server
```

The API is now at http://localhost:8445 and described at http://localhost:8445/openapi.json. For the web app, images and your own sign-in server, see [Running Sysler](docs/running.md).

## Use it from Claude

`MCP_URL` is the address Claude connects to, ending in `/mcp`. The sign-in server must allow that exact address for clients that register themselves, as `compose.yaml` does for the local one.

```
claude mcp add --transport http sysler http://localhost:8445/mcp
claude mcp login sysler
```

Claude can always read and change tasks. To let it share projects or use calendars too, open the link "transmission of my data" on the sign-in page and tick `sysler:share` or `sysler:calendar`. To allow more later, sign in again. To allow less, sign out of the sign-in server first.

Claude acts as the person who signs in. A token for the REST API is refused at `/mcp`, and the other way around. `delete_task` puts a task in the trash, where it stays for 30 days.

## Docs

- **[Running Sysler](docs/running.md)**: web app, images, sign-in, export and import
- **[Using the API](docs/api.md)**: sync, boards, reminders, quick add and calendars
- **[Working on Sysler](docs/development.md)**: tests and releases
- **[Features](FEATURES.md)**: compared with other planners, and what might come next
- **[Changelog](CHANGELOG.md)**

## Status

Early, and used by the people who make it. Things still change between versions, so take a backup before you update.

## Licence

None yet. You can read the code, but all rights are reserved, so please don't use, copy or sell it. If you'd like to use it, [open an issue](https://github.com/Saturate/sysler/issues).

## Credits

- The flower in the Freesia theme is figure 35 in volume 2 of Nicholson's Illustrated Dictionary of Gardening (1884), from the [University of California scan](https://archive.org/details/illustrateddicti02nichiala), which is marked not in copyright.
- Cormorant Garamond, Alegreya Sans and Geist are used under the SIL Open Font License. The licences are next to the fonts in `web/src/look/fonts/`.
