# Deployment

The app runs as one container that listens on `127.0.0.1:8000` and keeps everything in the
Docker volume `data`. A reverse proxy in front of it terminates TLS.

## 1. Configure

On the server:

```bash
git clone <repository> typerek && cd typerek
cp .env.example .env && chmod 600 .env
```

Edit `.env`:

- `SECRET_KEY_BASE`: the output of `openssl rand -hex 32`.
- `PUBLIC_URL`: the public address, such as `https://typerek.example.com`.
- `UID` and `GID`: the output of `id -u` and `id -g`.
- The `VAPID_*` keys, if you want [push notifications](#push-notifications).

If the old Rails version still runs on this server, take a last dump of its database and
stop it with its own `docker compose down` before switching to this version. Without `-v`
this keeps its `postgres` volume. Start from a fresh `.env`, as the old one has different
variables.

## 2. Build

```bash
docker compose build
```

## 3. Fill the database

Do one of the following, before the first start.

**From scratch**, with a single admin:

```bash
docker compose run --rm -e TYPEREK_ADMIN_USERNAME=admin -e TYPEREK_ADMIN_PASSWORD=change-me \
  typerek create-admin
```

**From the dumps of past editions.** Copy a directory with the dumps, the manifest and the
players list to `history/` next to `docker-compose.yaml` (git ignores it), then:

```bash
docker compose run --rm -v "$PWD/history:/history:ro" typerek import /history/history.json
```

It prints a line for each edition, with its winner. The import is all or nothing: if
anything is wrong, the database stays empty and you can run it again. Afterwards delete
`history/` from the server, as the dumps contain password hashes and e-mail addresses.

### The manifest

`history.json` lists the editions, oldest first. Its paths are relative to the file:

```json
{
  "players": "players.csv",
  "accounts": "2026",
  "editions": [
    { "id": "2024", "dump": "2024.sql", "tournament": "Euro 2024" },
    { "id": "2024-b", "dump": "2024-b.sql", "tournament": "Euro 2024", "pool": "Other league" },
    { "id": "2026", "dump": "2026.sql", "tournament": "World Cup 2026", "rewarded_positions": 5 }
  ]
}
```

- `dump` is a plain-text `pg_dump` of a single database, or the SQLite file of the first
  edition.
- `accounts` names the edition that accounts, admin rights, passwords and settings come
  from. People known only from other editions get an account without a password; an admin
  can send them an invitation.
- Editions with the same `tournament` are separate leagues of it, told apart by `pool`.
  Their matches must be the same.

`players.csv` tells who is who, as people changed their usernames. Its columns are `osoba`
(person), `nick` (username) and `edycje` (ids of the editions, separated by spaces). Rows
with the same `osoba` become one account. Every username in the dumps must be listed.

The import stops if any ranking comes out different than in the original database. E-mail
addresses, comments and push subscriptions are not imported.
[`server/tests/history`](../server/tests/history) has a complete example.

### Starting over

This **deletes the whole database**:

```bash
docker compose down -v
```

## 4. Start

```bash
docker compose up -d
docker compose ps           # "healthy" after a minute
```

Then point the reverse proxy at `http://127.0.0.1:8000`. On NixOS:

```nix
services.nginx.virtualHosts."typerek.example.com" = {
  enableACME = true;
  forceSSL = true;
  locations."/".proxyPass = "http://127.0.0.1:8000";
};
```

Sign in, add the new tournament under *Turnieje* and its matches under *Mecze*. Players
join it by accepting an invitation, by placing their first bet in it, or when an admin
confirms them. Until then they get no reminders, so announce the start under
*Powiadomienia*.

## Push notifications

```bash
docker compose run --rm typerek vapid-keys
```

Put both keys in `.env`, along with `VAPID_SUBJECT=mailto:you@example.com`. The public key
is built into the frontend, so rebuild: `docker compose up --build -d`. Keep the keys:
after a change every player has to turn notifications on again.

## Backups

[`scripts/backup.sh`](../scripts/backup.sh) saves a consistent copy of the database to
`backups/`, also while the app runs. Daily at 3:00, keeping two weeks:

```cron
0 3 * * * cd /path/to/typerek && scripts/backup.sh && find backups -name 'typerek_*.sqlite3' -mtime +14 -delete
```

Copy the backups off the server and treat them as secrets.

To restore one, **replacing the current database**:

```bash
docker compose down
docker compose run --rm -v "$PWD/backups:/backups:ro" --entrypoint sh typerek -c \
  'rm -f /data/typerek.sqlite3-* && cp /backups/typerek_2028-06-10_0300.sqlite3 /data/typerek.sqlite3'
docker compose up -d
```

## Updates

```bash
scripts/backup.sh
git pull
docker compose up --build -d
```

The server updates the database schema by itself when it starts.

## Settings

Compose passes these from `.env`. `docker compose run --rm typerek help` lists the
commands.

| Variable | Default | Meaning |
|---|---|---|
| `SECRET_KEY_BASE` | required | Signs access and invitation tokens |
| `PUBLIC_URL` | from the request | Address used in invitation links |
| `TYPEREK_DISCORD_URL` | unset | Invite shown to signed-in users |
| `VAPID_PUBLIC_KEY` | unset | Web Push key built into the frontend |
| `VAPID_PRIVATE_KEY`, `VAPID_SUBJECT` | unset | Web Push on the server |
| `DOCKER_WEB_PORT_FORWARD` | `127.0.0.1:8000` | Published address |
| `UID`, `GID` | `1000` | Owner of the database, set when building |

Outside Docker, the server also reads `PORT` (`8000`), `DATABASE_PATH`
(`typerek.sqlite3`) and `PUBLIC_DIR` (`public`, the built frontend).
