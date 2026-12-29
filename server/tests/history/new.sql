-- PostgreSQL database dump

COPY public.users (id, username, admin, fin, invited_by_id, invitation_accepted_at, created_at, password_digest, settings) FROM stdin;
10	amy_b	t	f	99	2026-01-01 00:00:00	2026-01-01 00:00:00.5	digest	{"push_enabled": true, "bet_lock": true, "favorite_user_ids": [12, 99]}
12	cat	f	f	10	\N	2026-01-01 00:00:00	\N	{}
\.

COPY public.matches (id, team_a, team_b, start, win_a, tie, win_b, win_tie_a, win_tie_b, not_tie, result_a, result_b) FROM stdin;
1	Meksyk	RPA	2026-06-11 19:00:00	1.5	3.2	4	1.1	2.1	1.2	\N	\N
\.

COPY public.answers (id, match_id, user_id, result, created_at, updated_at, locked) FROM stdin;
1	1	10	5	2024-06-14 19:00:00	2024-06-14 19:00:00	t
\.

