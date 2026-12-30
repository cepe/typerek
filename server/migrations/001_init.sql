-- Timestamps are UTC text in the fixed-width form 'YYYY-MM-DD HH:MM:SS.ffffff',
-- so comparing them as strings compares them as instants.

CREATE TABLE users (
    id                     INTEGER PRIMARY KEY AUTOINCREMENT,
    username               TEXT    NOT NULL UNIQUE,
    password_digest        TEXT,
    admin                  INTEGER NOT NULL DEFAULT 0 CHECK (admin IN (0, 1)),
    invited_by_id          INTEGER REFERENCES users (id) ON DELETE SET NULL,
    invitation_accepted_at TEXT,
    settings               TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
    created_at             TEXT    NOT NULL,
    updated_at             TEXT    NOT NULL
) STRICT;
CREATE INDEX users_invited_by ON users (invited_by_id);

CREATE TABLE tournaments (
    id   INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT    NOT NULL UNIQUE
) STRICT;

-- A group of players competing in one tournament. Most tournaments have a single,
-- unnamed pool.
CREATE TABLE pools (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    tournament_id      INTEGER NOT NULL REFERENCES tournaments (id),
    name               TEXT,
    rewarded_positions INTEGER NOT NULL DEFAULT 0 CHECK (rewarded_positions >= 0)
) STRICT;
CREATE UNIQUE INDEX pools_tournament_name ON pools (tournament_id, ifnull(name, ''));

CREATE TABLE participations (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    pool_id  INTEGER NOT NULL REFERENCES pools (id),
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The name the user played under at the time.
    username TEXT    NOT NULL,
    fin      INTEGER NOT NULL DEFAULT 0 CHECK (fin IN (0, 1)),
    UNIQUE (pool_id, user_id)
) STRICT;
CREATE INDEX participations_user ON participations (user_id);

CREATE TABLE matches (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    tournament_id INTEGER NOT NULL REFERENCES tournaments (id),
    team_a     TEXT NOT NULL,
    team_b     TEXT NOT NULL,
    start      TEXT NOT NULL,
    win_a      REAL,
    tie        REAL,
    win_b      REAL,
    win_tie_a  REAL,
    win_tie_b  REAL,
    not_tie    REAL,
    result_a   INTEGER,
    result_b   INTEGER,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK ((result_a IS NULL) = (result_b IS NULL))
) STRICT;
CREATE INDEX matches_tournament_start ON matches (tournament_id, start);

CREATE TABLE answers (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    match_id   INTEGER NOT NULL REFERENCES matches (id) ON DELETE CASCADE,
    participation_id INTEGER NOT NULL REFERENCES participations (id) ON DELETE CASCADE,
    result     TEXT    NOT NULL
        CHECK (result IN ('win_a', 'tie', 'win_b', 'win_tie_a', 'win_tie_b', 'not_tie')),
    locked     INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1)),
    created_at TEXT    NOT NULL,
    updated_at TEXT    NOT NULL,
    UNIQUE (match_id, participation_id)
) STRICT;
CREATE INDEX answers_participation ON answers (participation_id);

CREATE TABLE push_subscriptions (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    endpoint   TEXT    NOT NULL UNIQUE,
    p256dh     TEXT    NOT NULL,
    auth       TEXT    NOT NULL,
    user_agent TEXT,
    created_at TEXT    NOT NULL,
    updated_at TEXT    NOT NULL
) STRICT;
CREATE INDEX push_subscriptions_user ON push_subscriptions (user_id);

-- One row per reminder window already covered, so reminders are never sent twice.
CREATE TABLE match_reminders (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    participation_id INTEGER NOT NULL REFERENCES participations (id) ON DELETE CASCADE,
    match_id     INTEGER NOT NULL REFERENCES matches (id) ON DELETE CASCADE,
    window_hours INTEGER NOT NULL,
    created_at   TEXT    NOT NULL,
    updated_at   TEXT    NOT NULL,
    UNIQUE (participation_id, match_id, window_hours)
) STRICT;
CREATE INDEX match_reminders_match ON match_reminders (match_id);

-- Messages waiting for delivery. Rows are written in the same transaction as the
-- change that caused them, so a restart never loses a notification.
CREATE TABLE push_outbox (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    subscription_id INTEGER NOT NULL REFERENCES push_subscriptions (id) ON DELETE CASCADE,
    payload         TEXT    NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT    NOT NULL,
    -- When the message stops being news.
    expires_at      TEXT    NOT NULL
) STRICT;
CREATE INDEX push_outbox_due ON push_outbox (next_attempt_at);
CREATE INDEX push_outbox_subscription ON push_outbox (subscription_id);
