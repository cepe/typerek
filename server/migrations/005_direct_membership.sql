-- People are now added to pools directly instead of being invited and asked. Those whose
-- answer was still awaited take part, unless the tournament is over, as they could not have
-- accepted any more.
INSERT INTO participations (pool_id, user_id, username)
SELECT pools.id, users.id, users.username
FROM pool_invitations
JOIN pools ON pools.id = pool_invitations.pool_id
JOIN users ON users.id = pool_invitations.user_id
WHERE ifnull(
    (SELECT max(start) FROM matches WHERE matches.tournament_id = pools.tournament_id)
        > strftime('%Y-%m-%d %H:%M:%S', 'now', '-7 days'),
    1)
ON CONFLICT DO NOTHING;

DROP TABLE pool_invitations;
