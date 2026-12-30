-- Invitations to a pool that wait for an answer. Accepting one makes a participation out
-- of it, declining deletes it.
CREATE TABLE pool_invitations (
    pool_id INTEGER NOT NULL REFERENCES pools (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (pool_id, user_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX pool_invitations_user ON pool_invitations (user_id);
