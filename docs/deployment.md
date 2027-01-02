# Deployment

The app is one program with the frontend inside and an SQLite file next to it. A reverse
proxy in front of it terminates TLS. This page runs it with Docker Compose, where it listens
on `127.0.0.1:8000` and keeps everything in the volume `data`. See [below](#without-docker)
for running the program itself.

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
- `VAPID_PRIVATE_KEY` and `VAPID_SUBJECT`, if you want [push notifications](#push-notifications).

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
services.nginx.virtualHosts."typerek.example.com" = {
  enableACME = true;
  forceSSL = true;
  locations."/" = {
    proxyPass = "http://127.0.0.1:8000";
    recommendedProxySettings = true;
  };
};
```

The proxy has to add the client's address to `X-Forwarded-For`, or replace the header, as
nginx does with these settings and Caddy by default. The server counts wrong passwords by that
address: after 20 it refuses to sign anyone in from there, for up to 10 minutes.

Sign in, add the new tournament under *Turnieje* and its matches under *Mecze*. Then
add its players under *Gracze*: everyone from a past edition at once, or one by one. They
take part right away, so those who can sign in just need to hear about it, under
*Powiadomienia* or elsewhere. The others need a link, which works for 72 hours: *Pokaż
wszystkie linki* lists them all. Each sets one person's password, so send them privately.
Anyone who turns out not to play can be removed as long as they have no bets.

## Push notifications

```bash
docker compose run --rm typerek vapid-key
```

Put the key in `.env`, along with `VAPID_SUBJECT=mailto:you@example.com`, and start the app
again with `docker compose up -d`. Keep the key: after a change
players get no notifications until they open the app again.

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
| `VAPID_PRIVATE_KEY`, `VAPID_SUBJECT` | unset | Web Push; off without the key |
| `DOCKER_WEB_PORT_FORWARD` | `127.0.0.1:8000` | Published address |
| `TRUST_FORWARDED_FOR` | `true` | Take the address of a client from `X-Forwarded-For`; set to `false` if the published address can be reached without the proxy |
| `UID`, `GID` | `1000` | Owner of the database, set when building; keep them after the first start |

## Without Docker

`scripts/build-release.sh` builds `dist/typerek`, a static binary for x86-64 Linux that needs
no other files, except the CA certificates of the system for push notifications. CI builds and
tests the same one. `typerek help` lists its commands; on their own they work like above,
for example:

```bash
export DATABASE_PATH=/var/lib/typerek/typerek.sqlite3
typerek import /path/to/history/history.json
umask 077                               # a copy contains password hashes
typerek backup /path/to/copy.sqlite3    # a new file; also while the server runs
```

`backup` never changes the database, not even its schema. So a copy made before an update,
with either version, is what the previous version needs to go back.

The server reads the same settings, except those of Docker, and these:

| Variable | Default | Meaning |
|---|---|---|
| `LISTEN_ADDRESS`, `PORT` | `127.0.0.1`, `8000` | Where the server listens |
| `DATABASE_PATH` | `typerek.sqlite3` | The database; its directory must be writable |
| `TRUST_FORWARDED_FOR` | `false` | Believe `X-Forwarded-For` from any address, not only from this machine |
| `PUBLIC_DIR` | unset | A built frontend to serve instead of the one inside |
| `RUST_LOG` | `info` | What to log |

`GET /up` responds with 200 as long as the server can read its database, and with 503
otherwise.

## Demo data

To try the app with everything in it, on a development machine:

```bash
(cd frontend && npm ci && npm run build)
cd server
cargo run --example demo     # writes demo.sqlite3, replacing it
SECRET_KEY_BASE=demo DATABASE_PATH=demo.sqlite3 PUBLIC_DIR=../frontend/dist PORT=8100 cargo run
```

Then open <http://localhost:8100>. In PowerShell set the variables first, such as
`$env:DATABASE_PATH = 'demo.sqlite3'`. Everyone's password is `demo-haslo-123`; never use
this data on a server that others can reach.

| Account | What it shows |
|---|---|
| `Ania-admin` | Administrator, with bet locking, favourites, virtual players and both strategies on |
| `Bartek` | An ordinary player |
| `Marta` | May add players to the league *Biuro* |
| `Olek-wyniki` | May enter the results of the current tournament |
| `Ola` | Has no password yet, for the link that sets one |
| `Jakub` | Kuba's older username, for merging the two accounts |
| `Piotr` | Played only in the past edition, to add to the current one |

There are two tournaments: a finished *Euro (demo)* and the current *Mistrzostwa (demo)* with
the leagues *Biuro* and *Rodzina*. The current one has:

- finished matches, so there are rankings, histories and team statistics;
- two matches in progress with a live score and one without;
- two that started hours ago and still wait for the result, one of them with a live score;
- matches open for bets: one that starts soon, with a locked bet of Ania's, one without bets
  and one without odds.

The times are relative to the moment of filling, so fill it again once the matches in progress
have grown old; stop the server first. Push notifications need a [key](#push-notifications)
and a browser that subscribes, so the data has none.

The data is in [`server/demo/data.sql`](../server/demo/data.sql). A feature that needs new
data should add it there and to the list above; `cargo test --test demo` fails when a new
table stays empty.
