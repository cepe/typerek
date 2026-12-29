-- PostgreSQL database dump

COPY public.users (id, username, admin, fin, invited_by_id, invitation_accepted_at, created_at) FROM stdin;
1	amy_b 	t	f	\N	2024-06-14 19:00:00	2024-06-14 19:00:00
\.

COPY public.matches (id, team_a, team_b, start, win_a, tie, win_b, win_tie_a, win_tie_b, not_tie, result_a, result_b) FROM stdin;
7	Szkocja	Niemcy	2024-06-14 19:00:00	4	3.2	1.5	2.1	1.1	1.2	1	5
8	Hiszpania	Włochy	2024-06-20 19:00:00	1.5	3.2	4	1.1	2.1	1.2	0	0
\.

COPY public.answers (id, match_id, user_id, result, created_at, updated_at) FROM stdin;
1	7	1	4	2024-06-14 19:00:00	2024-06-14 19:00:00
\.

