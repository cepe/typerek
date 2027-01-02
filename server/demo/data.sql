-- Demo data that shows every feature, for `cargo run --example demo`. See docs/deployment.md.
--
-- It is loaded into a new database that has only the administrator Ania-admin, whose password
-- everyone gets. Times are relative to now, so load it again once the matches in progress
-- have grown old. A test fails when a new table stays empty: add rows for it here.

-- Ola has no password yet and needs a link. Jakub is Kuba under an older username, to merge.
CREATE TEMP TABLE demo_users (id, username, password, settings);
INSERT INTO demo_users VALUES
    (2, 'Bartek', 1, '{}'),
    (3, 'Kuba',   1, '{}'),
    (4, 'Marta',  1, '{}'),
    (5, 'Olek-wyniki',   1, '{}'),
    (6, 'Zosia',  1, '{}'),
    (7, 'Tomek',  1, '{}'),
    (8, 'Ola',    0, '{}'),
    (9, 'Jakub',  1, '{}'),
    (10, 'Piotr', 1, '{}');

INSERT INTO users (id, username, password_digest, invitation_accepted_at, settings, created_at, updated_at)
SELECT id, username,
    iif(password, (SELECT password_digest FROM users WHERE username = 'Ania-admin'), NULL),
    iif(password, strftime('%Y-%m-%d %H:%M:%S.000000', 'now', '-30 days'), NULL),
    settings,
    strftime('%Y-%m-%d %H:%M:%S.000000', 'now', '-30 days'),
    strftime('%Y-%m-%d %H:%M:%S.000000', 'now', '-30 days')
FROM demo_users;

-- Ania has the optional features switched on, everyone else the defaults.
UPDATE users SET settings =
    '{"bet_lock":true,"virtual_players":true,"seed_strategy":true,"rule_strategy":true,"favorite_user_ids":[2,4]}'
WHERE username = 'Ania-admin';

INSERT INTO tournaments (id, name) VALUES (1, 'Euro (demo)'), (2, 'Mistrzostwa (demo)');
INSERT INTO pools (id, tournament_id, name, rewarded_positions) VALUES
    (1, 1, NULL, 2),
    (2, 2, 'Rodzina', 1),
    (3, 2, 'Biuro', 3); -- The newest, so the one shown first.

-- Piotr played only in the past and can be added to this edition.
INSERT INTO participations (pool_id, user_id, username, fin)
SELECT pool, users.id, users.username, fin
FROM (
    SELECT 1 AS pool, column1 AS name, 1 AS fin
    FROM (VALUES ('Ania-admin'), ('Bartek'), ('Jakub'), ('Marta'), ('Piotr'))
    UNION ALL
    SELECT 3, column1, column2
    FROM (VALUES ('Ania-admin', 1), ('Bartek', 1), ('Kuba', 1), ('Marta', 1), ('Olek-wyniki', 0), ('Zosia', 0), ('Tomek', 1), ('Ola', 0))
    UNION ALL
    SELECT 2, column1, 0 FROM (VALUES ('Ania-admin'), ('Zosia'), ('Olek-wyniki'))
) AS played
JOIN users ON users.username = played.name;

-- Marta may add players to Biuro, Olek may enter the results.
INSERT INTO inviters (pool_id, user_id) SELECT 3, id FROM users WHERE username = 'Marta';
INSERT INTO scorekeepers (tournament_id, user_id) SELECT 2, id FROM users WHERE username = 'Olek-wyniki';

-- `start` is relative to now. Odds are for 1, X, 2, 1X, X2 and 12, and the bets are those of
-- Ania, Bartek, Kuba, Marta, Olek, Zosia, Tomek, Jakub and Piotr.
CREATE TEMP TABLE demo_matches (
    id, tournament, team_a, team_b, start, w1, x, w2, w1x, x2, w12, a, b,
    ania, bartek, kuba, marta, olek, zosia, tomek, jakub, piotr
);
INSERT INTO demo_matches VALUES
    -- The past edition.
    (1, 1, 'Polska', 'Austria', '-400 days', 2.4, 3.2, 3.0, 1.4, 1.55, 1.3, 1, 3, '1', '2', NULL, 'X2', NULL, NULL, NULL, 'X', '12'),
    (2, 1, 'Francja', 'Holandia', '-399 days', 2.0, 3.3, 3.8, 1.25, 1.75, 1.3, 0, 0, 'X', '1X', NULL, '1', NULL, NULL, NULL, 'X2', '2'),
    (3, 1, 'Hiszpania', 'Włochy', '-398 days', 1.8, 3.5, 4.5, 1.2, 1.95, 1.28, 1, 0, '1', '1', NULL, 'X', NULL, NULL, NULL, '1X', '12'),
    -- Finished.
    (4, 2, 'Niemcy', 'Szkocja', '-4 days', 1.3, 5.0, 9.0, 1.05, 3.2, 1.15, 3, 1, '1', '1', '12', '1', 'X', '1X', 'X', NULL, NULL),
    (5, 2, 'Polska', 'Czechy', '-3 days', 1.9, 3.4, 4.1, 1.22, 1.85, 1.3, 1, 1, '1X', 'X', '1', 'X', '1', 'X2', '2', NULL, NULL),
    (6, 2, 'Holandia', 'Serbia', '-2 days', 1.5, 4.0, 6.5, 1.1, 2.5, 1.22, 0, 2, 'X2', '2', '1', '1X', '2', '12', 'X', NULL, NULL),
    (7, 2, 'Włochy', 'Turcja', '-1 days', 1.7, 3.6, 5.0, 1.15, 2.1, 1.27, 2, 0, '1', '1', 'X', '1', '12', '2', '1X', NULL, NULL),
    -- Started long ago: one nobody has reported, one with a live score left behind.
    (8, 2, 'Belgia', 'Dania', '-5 hours', 1.9, 3.4, 4.2, 1.22, 1.9, 1.3, NULL, NULL, '1', 'X', '1X', NULL, '2', '12', '1', NULL, NULL),
    (9, 2, 'Portugalia', 'Chorwacja', '-4 hours', 1.6, 3.8, 5.5, 1.15, 2.3, 1.25, NULL, NULL, 'X', '1', '1', 'X2', '1X', NULL, '2', NULL, NULL),
    -- In progress: two with a live score, one without.
    (10, 2, 'Polska', 'Holandia', '-50 minutes', 4.1, 3.6, 1.85, 1.95, 1.22, 1.3, NULL, NULL, '1X', '2', '1', '2', '12', NULL, 'X', NULL, NULL),
    (11, 2, 'Hiszpania', 'Włochy', '-35 minutes', 2.05, 3.2, 3.9, 1.35, 1.75, 1.34, NULL, NULL, 'X2', '1', '1X', 'X', '2', 'X', '1', NULL, NULL),
    (12, 2, 'Francja', 'Belgia', '-20 minutes', 1.9, 3.4, 4.2, 1.22, 1.9, 1.3, NULL, NULL, '1', 'X2', '1X', '2', '1', 'X', '12', NULL, NULL),
    -- Open for bets; the last one has no odds yet.
    (13, 2, 'Anglia', 'Chorwacja', '+2 hours', 1.7, 3.5, 5.0, 1.15, 2.05, 1.27, NULL, NULL, '1', NULL, 'X', '1', NULL, '1X', NULL, NULL, NULL),
    (14, 2, 'Szwajcaria', 'Węgry', '+1 days', 2.2, 3.1, 3.4, 1.3, 1.62, 1.33, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
    (15, 2, 'Niemcy', 'Francja', '+5 days', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL);

INSERT INTO matches (id, tournament_id, team_a, team_b, start, win_a, tie, win_b, win_tie_a, win_tie_b, not_tie,
    result_a, result_b, created_at, updated_at)
SELECT id, tournament, team_a, team_b, strftime('%Y-%m-%d %H:%M:%S.000000', 'now', start), w1, x, w2, w1x, x2, w12, a, b,
    strftime('%Y-%m-%d %H:%M:%S.000000', 'now'), strftime('%Y-%m-%d %H:%M:%S.000000', 'now')
FROM demo_matches;

-- A bet goes to each pool of the tournament its author plays in.
INSERT INTO answers (match_id, participation_id, result, created_at, updated_at)
SELECT bets.id, participations.id,
    CASE bets.bet WHEN '1' THEN 'win_a' WHEN 'X' THEN 'tie' WHEN '2' THEN 'win_b'
        WHEN '1X' THEN 'win_tie_a' WHEN 'X2' THEN 'win_tie_b' WHEN '12' THEN 'not_tie' END,
    strftime('%Y-%m-%d %H:%M:%S.000000', 'now'), strftime('%Y-%m-%d %H:%M:%S.000000', 'now')
FROM (
    SELECT id, tournament, 'Ania-admin' AS name, ania AS bet FROM demo_matches
    UNION ALL SELECT id, tournament, 'Bartek', bartek FROM demo_matches
    UNION ALL SELECT id, tournament, 'Kuba', kuba FROM demo_matches
    UNION ALL SELECT id, tournament, 'Marta', marta FROM demo_matches
    UNION ALL SELECT id, tournament, 'Olek-wyniki', olek FROM demo_matches
    UNION ALL SELECT id, tournament, 'Zosia', zosia FROM demo_matches
    UNION ALL SELECT id, tournament, 'Tomek', tomek FROM demo_matches
    UNION ALL SELECT id, tournament, 'Jakub', jakub FROM demo_matches
    UNION ALL SELECT id, tournament, 'Piotr', piotr FROM demo_matches
) AS bets
JOIN users ON users.username = bets.name
JOIN pools ON pools.tournament_id = bets.tournament
JOIN participations ON participations.pool_id = pools.id AND participations.user_id = users.id
WHERE bets.bet IS NOT NULL;

-- Ania has locked a bet on a match to come.
UPDATE answers SET locked = 1
WHERE match_id = 13 AND participation_id IN
    (SELECT participations.id FROM participations JOIN users ON users.id = user_id WHERE users.username = 'Ania-admin');

INSERT INTO live_scores (match_id, result_a, result_b, updated_by, updated_at)
SELECT column1, column2, column3, users.id, strftime('%Y-%m-%d %H:%M:%S.000000', 'now', column4)
FROM (VALUES (9, 2, 2, '-150 minutes'), (10, 1, 0, '-4 minutes'), (11, 1, 1, '-2 minutes'))
JOIN users ON users.username = 'Olek-wyniki';

DROP TABLE demo_users;
DROP TABLE demo_matches;
