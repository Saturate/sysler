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
| **Repeats** | "Every other Tuesday", "the last day of the month", or "3 months after I last did it". People can take turns, so the next one goes to somebody else |
| **Reminders** | Sent by the server to your phone, computer or [ntfy](https://ntfy.sh), also with every app closed. They can nag until it's done |
| **Calendars** | Your Outlook.com and Fastmail events beside your tasks, read-only. Your tasks in any calendar app that supports CalDAV, where you can add, move and rename them |
| **Quick add** | "take out bins every monday 8:00 #home", in English or Danish |
| **Languages** | English and Danish, also in reminders. [Adding one](docs/development.md#languages) is a file to translate |
| **Offline** | The web app installs on phones and computers, and works without a connection |
| **AI assistants** | [MCP](https://modelcontextprotocol.io) server. The assistant signs in as you, with the permissions you gave it |
| **Sign-in** | Your own OpenID Connect server, such as [Rauthy](https://github.com/sebadob/rauthy). People never have a password in Sysler |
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

You need Docker and [Rust](https://rustup.rs). This starts the server with a database, ntfy, and a local Rauthy with test people in it:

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

The API is now at http://localhost:8445 and described at http://localhost:8445/openapi.json. For the web app and images, see [Running Sysler](docs/running.md).

## Sign-in servers

Sysler is built and tested with Rauthy. It follows open standards and has nothing made for Rauthy alone, so other OpenID Connect servers should work if they meet [these requirements](docs/running.md#your-own-sign-in-server). None has been tried yet. If you try one, [tell us how it went](https://github.com/Saturate/sysler/issues).

## Use it from Claude

```
claude mcp add --transport http sysler http://localhost:8445/mcp
claude mcp login sysler
```

Claude acts as the person who signs in, and you choose there what it may do. Tasks it deletes stay in the trash for 30 days. [More about connecting Claude](docs/running.md#claude-and-other-assistants).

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
