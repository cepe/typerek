-- Rights given to players by an administrator, who has all of them anyway. They are
-- separate from taking part: one can help without playing.

-- Who may invite people to a pool and confirm that they have settled up.
CREATE TABLE inviters (
    pool_id INTEGER NOT NULL REFERENCES pools (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (pool_id, user_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX inviters_user ON inviters (user_id);

-- Who may manage the matches and their results, which all pools of a tournament share.
CREATE TABLE scorekeepers (
    tournament_id INTEGER NOT NULL REFERENCES tournaments (id) ON DELETE CASCADE,
    user_id       INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (tournament_id, user_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX scorekeepers_user ON scorekeepers (user_id);
