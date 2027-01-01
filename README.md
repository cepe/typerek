# Typerek

Predict the outcomes of football-championship matches with your friends.

One small program with an SQLite file: a Rust server that exposes a JSON API under `/api/v1`
and serves the React app, which is built into it, from the same origin. It keeps every
edition of the game. Each tournament has its own matches, bets and ranking, and the player's
newest one is shown by default.

## Quick start

With Docker and Docker Compose installed:

```bash
cp .env.example .env        # then set SECRET_KEY_BASE
docker compose build
docker compose run --rm -e TYPEREK_ADMIN_USERNAME=admin -e TYPEREK_ADMIN_PASSWORD=change-me \
  typerek create-admin
docker compose up -d        # http://localhost:8000
```

Sign in, add a tournament under *Turnieje* and its matches under *Mecze*. The list next
to the name of the app says which tournament the pages are about and switches to another one.

- **Użytkownicy** has all accounts. A new person gets a link with which they set a password.
- **Gracze** has the players of one league, a group of players in a tournament. Add people who have
  an account there, one by one or all players of another league at once, such as the previous
  edition, and confirm that they have settled up.

A player can be removed from a league, and a league deleted, only as long as they have no bets. The
matches are deleted along with the last league of a tournament. A week after the last match the list
of players is closed.

The whole schedule can be added at once: *Mecze* → *Wiele meczów* takes a match in each line,
with the start in Polish time, and shows them before adding. Pasting it again adds only what is
missing, and asks about matches that may have been moved. The other tab edits the teams, times
and odds of all matches to come, for instance once the pairs of the next round are known.

Players see only the leagues they take part in or help to run. Administrators see everything, and
only they add and delete tournaments, delete accounts and reset passwords. They can let others help:

- **Zaprasza**, for one league: adds and removes its players, and confirms that they have settled
  up. Give it to people you trust: they can get a link for any account that has no password yet.
- **Mecze i wyniki**, for a whole tournament, as its leagues share the matches: adds, edits
  and deletes matches, and enters the results.

When someone turns out to have played under another username, an administrator can merge the
two accounts on the player's page (*Wszystkie edycje*). Past rankings keep the names they were
played under. The latest merge into an account can be undone there too.

[docs/deployment.md](docs/deployment.md) covers production: the reverse proxy, filling
the database with past editions, push notifications, backups and updates.

## Development

The server lives in [`server/`](server/), the frontend in [`frontend/`](frontend/).

```bash
cd server
export SECRET_KEY_BASE=dev
TYPEREK_ADMIN_USERNAME=admin TYPEREK_ADMIN_PASSWORD=change-me cargo run -- create-admin
cargo run                   # the API on :8000

cd frontend
npm install
npm run dev                 # http://localhost:5173, proxies /api to :8000
```

Check changes with `cargo fmt`, `cargo clippy --all-targets` and `cargo test`, and with
`npm test` and `npm run build`.

## WebMCP (AI agents)

The SPA registers [WebMCP](https://github.com/webmachinelearning/webmcp) tools on
`navigator.modelContext`, so in-browser AI agents can list matches, read rankings and
profiles, and place bets as the signed-in user. Browsers without native WebMCP get the
[`@mcp-b/global`](https://www.npmjs.com/package/@mcp-b/global) polyfill (lazy-loaded),
which the [MCP-B extension](https://docs.mcp-b.ai) bridges to MCP clients such as
Claude. Tools reuse the signed-in user's JWT and go through the same `/api/v1`
validation as the UI — betting still locks at match start. See
[`frontend/src/webmcp/`](frontend/src/webmcp/).

## Push notifications

The app sends [Web Push](https://developer.mozilla.org/en-US/docs/Web/API/Push_API)
notifications to opted-in users (no Firebase — the PWA's service worker talks directly to
the browser's push service). Two kinds:

- **Match result entered** — when someone saves a final score, everyone who opted in is
  told the result and that the ranking updated. Fired straight from the result update.
- **Unbet match reminders** — every 15 minutes the server nudges participants who haven't
  bet a match yet at 24h, 6h and 1h before kickoff (one push per window, deduplicated).
  Admins can also send an arbitrary broadcast from **Powiadomienia** in the nav (handy
  for testing).

Notifications are **opt-in and per-device**: each user enables them under **Ustawienia →
Powiadomienia push** on every device they want (it asks for browser permission and
registers that device); a notification then fans out to all of a user's devices. The
account-wide send flag is derived automatically — on while any device is subscribed.
Once on, they can pick which kinds they want — match results and/or unbet reminders —
independently.

> **iOS/iPadOS:** Web Push only works for a PWA **added to the home screen** (iOS 16.4+),
> not a regular Safari tab. This is an Apple limitation and applies to Firebase too.

See [the setup](docs/deployment.md#push-notifications).

## Credits

Team flags come from [flag-icons](https://github.com/lipis/flag-icons) (MIT). The package is
a frontend dependency, so all ~250 country flags are available; mapping a new team's name to
its ISO code in [`frontend/src/lib/flags.ts`](frontend/src/lib/flags.ts) is all that's needed.
