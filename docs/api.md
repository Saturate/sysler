# Using the API

Every client uses the same API, described at `/openapi.json`. This is what the description does not tell you.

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

## Taking turns

`set_turns` gives a repeating task an `order` of at least two people who can change the project, and `now`, whose turn it is. That person becomes the only assignee. The turns are under `repeat` on the task, and go away with it.

- When the task is done, the next one is assigned to the next person in the order. It does not matter who completed it, or how late.
- When somebody does another person's turn, set `now` to them before completing the task. The person after them is next.
- `set_assignee` lets somebody help once, without changing whose turn it is.
- Whoever has left the project, or can only look at it, is passed over. A turn they already have stays theirs until somebody takes it.

## Quick add

`POST /v1/quick-add` turns a line of Danish or English into a proposal for a task. It saves nothing: show the proposal, then send it as ordinary actions.

```
{"text": "take out bins every monday 8:00 #home", "zone": "Europe/Copenhagen", "project": "<id>"}
```

- Dates: `tomorrow`, `on friday`, `in 3 days`, `31 january`, `d. 24/12`, `om en uge`. Times: `8:00`, `at 8`, `8pm`, `kl. 8.30`.
- Repeats: `every other tuesday`, `every 3 months after completion`, `hver mandag og torsdag`, `den 1. i hver måned`.
- `#label`, and `!high`, `!low` or `!høj`, `!lav`. A label has an `id` when the project has one by that name.
- Anything else stays in the title, and `understood` lists the words that were used.

## Calendar apps

Fastmail, Apple Calendar, DAVx⁵ on Android and other apps that support CalDAV can show and change your tasks. Make a password for the app under Settings, then add a CalDAV account in the app with the address `https://your-sysler/dav/` and the username and password you got.

| App | Where to add it |
|---|---|
| Fastmail | Settings → Calendars → Add calendars from → Other CalDAV |
| Android | In [DAVx⁵](https://www.davx5.com), add an account with a base URL and username, then tick the calendars you want |
| iPhone and iPad | Settings → Apps → Calendar → Calendar Accounts → Add Account → Other → Add CalDAV Account. An account added from the Mail settings [can stay inactive](https://support.stalw.art/t/ios-26-6-caldav-account-remains-inactive-after-successful-discovery-and-options-on-principal-url/1405) |

- Every project is a calendar, in the colour it has in the web app. Choose which ones your apps show under Settings.
- In a project, every open task with a date is an event. A task with a time lasts half an hour, and one without lasts the whole day.
- An unfinished task from an earlier day is shown as a whole-day event on today, and follows along until it is done. Its real date stays the same until you move the event to another day or give it a time. Turn this off under Settings to keep such tasks on the day they were due.
- A task that repeats shows its next time only. Finished tasks leave the calendar.
- Add an event and it becomes a task in that project. A whole-day event, or one with a time in UTC, takes the time zone most of your dated tasks use.
- Move an event to change the task's date and time, and edit its title to rename the task. The length is always Sysler's own, so stretching an event does nothing.
- A task that repeats, or one in a project where you are a viewer, cannot be changed from the app. An event with a place, a description, guests, categories or a repeat is refused, because it would lose them as a task. So is one marked private, because everyone in the project can see a task. Some apps, such as DAVx⁵, then remove the event from the phone without saying why.
- Nothing can be deleted from the app, and an event cannot be moved to another project's calendar. Do both in Sysler.
- If somebody else changed the task first, an app that says which version it saw is refused and fetches the new one.
- The password opens the calendars and nothing else. It is shown once, and removing it stops the app at once.
- After ten wrong passwords in a row, further wrong ones have to wait a minute. The right one always works.

`GET`, `POST` and `DELETE /v1/app-passwords` do the same as Settings, and so do `GET /v1/app-projects` and `PUT /v1/app-projects/{project}` with `{"is_shown": false}`, and `GET` and `PUT /v1/app-settings` with `{"overdue_is_shown_today": false}`. Making a password takes `sysler:read`, `sysler:write` and `sysler:calendar`. Claude has no tool for it, because the password would stay in the conversation.

## Your other calendars

Add the private read-only link that Outlook.com or Fastmail gives you with `POST /v1/calendars`. A calendar is yours alone until you turn on `shared`, and then everyone with an account can see it. Only you can change or remove it.

Anyone who has the link can read the calendar, so the server encrypts it with `CALENDAR_KEY` and never shows it again. If you lose the key, add the links again. If a link leaks, reset it where the calendar lives. A link you give to Claude stays in that conversation, so add it over REST if you would rather not share it.

Each calendar is fetched when you add it and then every 15 minutes, over HTTPS only and never from an address inside your network. `updated_at` says how old the copy is. When a fetch fails, the last good copy stays and `problem` says why: `link_not_accepted`, for example, usually means the link was reset.

`GET /v1/events?from=2027-01-01&to=2027-01-31&zone=Europe/Copenhagen` lists events for up to a year. `GET /v1/today?zone=Europe/Copenhagen` puts overdue tasks, tasks due and events in one reply. It has the tasks assigned to you or to nobody, and `date` asks for another day.

- `ends` is the last day of a whole-day event, not the day after.
- In a calendar you share, others see that an event marked private is there, without its title or place.
- `incomplete` lists calendars that could not be shown in full, for example because they have not been fetched yet.
