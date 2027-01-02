-- The score of a match in progress, as entered by hand. It is kept apart from the result,
-- so it never counts: no points, no news, only a preview of the ranking.
CREATE TABLE live_scores (
    match_id   INTEGER PRIMARY KEY REFERENCES matches (id) ON DELETE CASCADE,
    result_a   INTEGER NOT NULL,
    result_b   INTEGER NOT NULL,
    updated_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    updated_at TEXT    NOT NULL
) STRICT;
CREATE INDEX live_scores_updated_by ON live_scores (updated_by);
