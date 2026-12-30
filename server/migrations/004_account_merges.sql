-- Accounts that turned out to belong to someone who also has another one. The account merged
-- into the other is gone; what is needed to bring it back is kept here.
CREATE TABLE account_merges (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    -- The account that was kept. Missing once that was merged into yet another one.
    user_id          INTEGER REFERENCES users (id) ON DELETE CASCADE,
    -- The account that is gone. Ids are never reused, so undoing the merge brings it back.
    removed_id       INTEGER NOT NULL,
    -- The usernames from before the merge.
    kept_username    TEXT NOT NULL,
    removed_username TEXT NOT NULL,
    -- What the account that was kept took over, as `Takeover` in the store.
    takeover         TEXT NOT NULL CHECK (json_valid(takeover)),
    created_at       TEXT NOT NULL
) STRICT;
CREATE INDEX account_merges_user ON account_merges (user_id);
