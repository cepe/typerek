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
stop it before switching to this version. In its directory:

```bash
docker compose stop web     # no more bets
docker compose exec -T postgres sh -c 'pg_dump -U "$POSTGRES_USER" typerek_production' > last.sql
docker compose down         # without -v, which would delete the database
```

 Start from a fresh `.env`, as the old one has different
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

It prints a line for each edition with its winner, then the accounts that have no password.
Compare the winners with what you remember, and look for people on the second list who
should have been recognised under another username. The import is all or nothing: if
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

- `dump` is a plain-text `pg_dump` of a single database (not `-Fc`, nor `--inserts`), or the SQLite file of the first
  edition.
- `accounts` names the edition that accounts, admin rights, passwords and settings come
  from. People known only from other editions get an account without a password and
  need a link to set one.
- Editions with the same `tournament` are separate leagues of it, told apart by `pool`.
  Their matches must be the same.
- `rewarded_positions` is how many top places win a prize; none by default.

`players.csv` tells who is who, as people changed their usernames. Its columns are `osoba`
(person), `nick` (username) and `edycje` (ids of the editions, separated by spaces). Rows
with exactly the same `osoba` become one account, others stay separate. Every username in the dumps must be listed.

The import stops if any ranking comes out different than the one computed from the dump. E-mail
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
services.nginx = {
  # Slows down guessing of passwords.
  appendHttpConfig = "limit_req_zone $binary_remote_addr zone=typerek_login:1m rate=10r/m;";
  virtualHosts."typerek.example.com" = {
    enableACME = true;
    forceSSL = true;
    locations."/" = {
      proxyPass = "http://127.0.0.1:8000";
      recommendedProxySettings = true;
    };
    locations."= /api/v1/auth/login" = {
      proxyPass = "http://127.0.0.1:8000";
      recommendedProxySettings = true;
      extraConfig = "limit_req zone=typerek_login burst=10 nodelay;";
    };
  };
};
```

Sign in, add the new tournament under *Turnieje* and its matches under *Mecze*. Then
invite people under *Zaproszenia*: everyone from a past edition at once, or one by one.
Those who can sign in will see the invitation in the app, so tell them about it under
*Powiadomienia* or elsewhere. The others need a link, which works for 72 hours: *Pokaż
wszystkie linki* lists them all. Each sets one person's password, so send them privately.
Until they join, players get no reminders. The leagues of past editions need no
invitations: whoever placed bets in one belongs to it.

## Push notifications

```bash
docker compose run --rm typerek vapid-keys
```

Put both keys in `.env`, along with `VAPID_SUBJECT=mailto:you@example.com`. The public key
is built into the frontend, so rebuild: `docker compose up --build -d`. Keep the keys:
after a change every player has to turn notifications on again.

## Backups

[`scripts/backup.sh`](../scripts/backup.sh) saves a consistent copy of the database to
`backups/`, also while the app runs. Run it as the user whose `UID` is in `.env`, not as
root, or the container will not be able to read the files back. Daily at 3:00, keeping two
weeks:

```cron
0 3 * * * cd /path/to/typerek && scripts/backup.sh && find backups -name 'typerek_*.sqlite3' -mtime +14 -delete
```

On NixOS, put the same line, with the user name before `cd`, in
`services.cron.systemCronJobs` and set `services.cron.enable = true`.

If a backup fails, the old ones are kept and cron mails the error, so make sure someone
gets that mail. Copy the backups off the server and treat them as secrets.

To restore one, **replacing the current database**:

```bash
docker compose down
docker compose run --rm -v "$PWD/backups:/backups:ro" --entrypoint sh typerek -c \
  'cp /backups/typerek_2028-06-10_0300.sqlite3 /data/new.sqlite3 &&
   rm -f /data/typerek.sqlite3-wal /data/typerek.sqlite3-shm &&
   mv /data/new.sqlite3 /data/typerek.sqlite3'
docker compose up -d
```

## Updates

```bash
scripts/backup.sh
git pull
docker compose up --build -d
```

The server updates the database schema by itself when it starts. An older version refuses
to run on a newer schema, so to go back, check out the previous commit, rebuild and restore
the backup made before the update.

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
| `UID`, `GID` | `1000` | Owner of the database, set when building; keep them after the first start |

Outside Docker, the server also reads `PORT` (`8000`), `DATABASE_PATH`
(`typerek.sqlite3`) and `PUBLIC_DIR` (`public`, the built frontend).
