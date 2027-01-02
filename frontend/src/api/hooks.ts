import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { QueryClient } from '@tanstack/react-query'
import api, { ApiClientError } from './client'
import { poolScope, useCurrentPool, usePoolScope } from '@/lib/pool'
import type { NewMatch } from '@/lib/schedule'
import type {
  AccountMerge,
  Answer,
  BetType,
  Career,
  ImportedMatch,
  InvitationCreated,
  InvitationInfo,
  InvitationLink,
  Match,
  MatchDetail,
  MatchList,
  MergePlan,
  Pool,
  LiveRanking,
  Ranking,
  RankingHistory,
  User,
  UserProfile,
  VirtualPlayerProfile,
} from './types'

export const queryKeys = {
  matches: ['matches'] as const,
  match: (id: number | string) => ['matches', String(id)] as const,
  ranking: ['ranking'] as const,
  liveRanking: ['ranking', 'live'] as const,
  rankingHistory: ['ranking', 'history'] as const,
  virtualPlayer: (key: string) => ['ranking', 'virtual', key] as const,
  pools: ['pools'] as const,
  careers: ['career'] as const,
  career: (id: number | string) => ['career', String(id)] as const,
  users: ['users'] as const,
  user: (id: number | string) => ['users', String(id)] as const,
  invitation: (token: string) => ['invitations', token] as const,
}

// ── Queries ───────────────────────────────────────────────────────────────────
// Reads a resource of the pool in scope (see lib/pool), once that is known.
function usePoolQuery<T>(
  queryKey: readonly unknown[],
  path: string,
  enabled = true,
  refetchInterval?: (data: T | undefined) => number | false,
) {
  const pool = usePoolScope()
  const known = useCurrentPool() !== undefined
  return useQuery<T>({
    queryKey: pool.key(queryKey),
    queryFn: () => api.get<T>(pool.api(path)),
    enabled: enabled && known,
    refetchInterval: refetchInterval && ((query) => refetchInterval(query.state.data as T | undefined)),
  })
}

// How often to look for news of a match in progress.
const LIVE_REFETCH = 30_000

// Keeps asking while one of the matches is played, and from the start of the next one.
function untilNextCheck(matches: Pick<Match, 'start' | 'finished'>[]): number | false {
  const waits = matches.filter((m) => !m.finished).map((m) => new Date(m.start).getTime() - Date.now())
  // A timer cannot wait for weeks.
  return waits.length > 0 && Math.min(Math.max(LIVE_REFETCH, Math.min(...waits)), 60 * 60_000)
}

export function useMatches() {
  return usePoolQuery<MatchList>(queryKeys.matches, '/matches', true, (list) =>
    untilNextCheck(list?.not_finished ?? []),
  )
}

export function useMatch(id: number | string) {
  return usePoolQuery<MatchDetail>(queryKeys.match(id), `/matches/${id}`, true, (match) =>
    untilNextCheck(match ? [match] : []),
  )
}

export function useRanking() {
  return usePoolQuery<Ranking>(queryKeys.ranking, '/ranking')
}

// Asked once a minute even with nothing in progress, as a match may start any time.
export function useLiveRanking() {
  return usePoolQuery<LiveRanking>(queryKeys.liveRanking, '/ranking/live', true, (ranking) =>
    ranking?.matches.length ? LIVE_REFETCH : 2 * LIVE_REFETCH,
  )
}

export function useRankingHistory(enabled: boolean) {
  return usePoolQuery<RankingHistory>(queryKeys.rankingHistory, '/ranking/history', enabled)
}

export function useUserProfile(id: number | string) {
  return usePoolQuery<UserProfile>(queryKeys.user(id), `/users/${id}`)
}

export function useVirtualPlayer(key: string) {
  return usePoolQuery<VirtualPlayerProfile>(queryKeys.virtualPlayer(key), `/ranking/virtual_players/${key}`)
}

export const poolsQuery = {
  queryKey: queryKeys.pools,
  queryFn: () => api.get<Pool[]>('/pools'),
  // Every page asks which pool it is about; new ones appear once in a blue moon.
  staleTime: 60_000,
}

export function usePools() {
  return useQuery(poolsQuery)
}

export function useCareer(id: number | string) {
  return useQuery({
    queryKey: queryKeys.career(id),
    queryFn: () => api.get<Career>(`/users/${id}/career`),
  })
}

// Works without any pool too, so that people can be invited first.
export function useUsers() {
  const pool = usePoolScope()
  return useQuery({
    queryKey: pool.key(queryKeys.users),
    queryFn: () => api.get<User[]>(pool.api('/users')),
  })
}

export function useInvitation(token: string) {
  return useQuery({
    queryKey: queryKeys.invitation(token),
    queryFn: () => api.get<InvitationInfo>(`/invitations/${token}`),
    retry: false,
  })
}

// ── Mutations ───────────────────────────────────────────────────────────────────
// Applies a change of the viewer's own bet to the cached list and match right away. It
// only ever touches the one match it targets, so on success these are not refetched.
// On failure the change is rolled back; a 422 or 404 means the cached view is stale (the
// match has since started or was deleted), so it is refetched too.
function useOwnBetMutation<V extends { matchId: number }>(
  request: (variables: V, url: (path: string) => string) => Promise<Answer>,
  patch: (variables: V) => Partial<Match>,
) {
  const qc = useQueryClient()
  const pool = usePoolScope()
  const listKey = pool.key(queryKeys.matches)
  const matchKey = (id: number) => pool.key(queryKeys.match(id))
  return useMutation({
    mutationFn: (variables: V) => request(variables, pool.api),
    onMutate: async (variables: V) => {
      const { matchId } = variables
      await Promise.all([
        qc.cancelQueries({ queryKey: listKey }),
        qc.cancelQueries({ queryKey: matchKey(matchId) }),
      ])
      const previous = {
        matches: qc.getQueryData<MatchList>(listKey),
        match: qc.getQueryData<MatchDetail>(matchKey(matchId)),
      }
      const fields = patch(variables)
      const patched = (match: Match) => (match.id === matchId ? { ...match, ...fields } : match)
      qc.setQueryData<MatchList>(
        listKey,
        (list) => list && { not_finished: list.not_finished.map(patched), finished: list.finished.map(patched) },
      )
      qc.setQueryData<MatchDetail>(matchKey(matchId), (match) => match && { ...match, ...fields })
      return previous
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: pool.key(queryKeys.ranking) })
      qc.invalidateQueries({ queryKey: queryKeys.pools })
    },
    onError: (error, { matchId }, previous) => {
      qc.setQueryData(listKey, previous?.matches)
      qc.setQueryData(matchKey(matchId), previous?.match)
      if (error instanceof ApiClientError && [404, 422].includes(error.status)) {
        qc.invalidateQueries({ queryKey: listKey })
        qc.invalidateQueries({ queryKey: matchKey(matchId) })
      }
    },
  })
}

export function usePlaceBet() {
  return useOwnBetMutation(
    ({ matchId, result }: { matchId: number; result: BetType }, url) =>
      api.put<Answer>(url(`/matches/${matchId}/bet`), { result }),
    ({ result }) => ({ my_answer: result }),
  )
}

// Locks or unlocks the viewer's bet on a match so it can't be changed by accident.
export function useToggleLock() {
  return useOwnBetMutation(
    ({ matchId, locked }: { matchId: number; locked: boolean }, url) =>
      api.put<Answer>(url(`/matches/${matchId}/lock`), { locked }),
    ({ locked }) => ({ my_locked: locked }),
  )
}

// A new, changed or deleted match affects the match list, the ranking and the summaries.
function useMatchMutation<T, V>(mutationFn: (variables: V, url: (path: string) => string) => Promise<T>) {
  const qc = useQueryClient()
  const pool = usePoolScope()
  return useMutation({
    mutationFn: (variables: V) => mutationFn(variables, pool.api),
    // Not awaited, so that callers can leave the page of a deleted match at once.
    onSuccess: () => {
      for (const queryKey of [
        queryKeys.matches,
        queryKeys.ranking,
        queryKeys.pools,
        queryKeys.careers,
      ]) {
        qc.invalidateQueries({ queryKey })
      }
    },
  })
}

export function useCreateMatch() {
  return useMatchMutation((attributes: Record<string, unknown>, url) =>
    api.post<MatchDetail>(url('/matches'), attributes),
  )
}

export function useUpdateMatch(id: number) {
  return useMatchMutation((attributes: Record<string, unknown>, url) =>
    api.put<MatchDetail>(url(`/matches/${id}`), attributes),
  )
}

// Sets the score so far of a match in progress, or removes it with null.
export function useSetLiveScore(id: number) {
  const qc = useQueryClient()
  const pool = usePoolScope()
  return useMatchMutation(async (score: { result_a: number; result_b: number } | null, url) => {
    const path = url(`/matches/${id}/live`)
    await (score ? api.put<null>(path, score) : api.delete(path))
    // Pending until the new score is shown, as the next tap counts on from it.
    await qc.refetchQueries({ queryKey: pool.key(queryKeys.match(id)) })
  })
}

// Tells what adding the matches would do, without adding them.
export function useScheduleCheck() {
  const pool = usePoolScope()
  return useMutation({
    mutationFn: (matches: NewMatch[]) =>
      api.post<ImportedMatch[]>(pool.api('/matches/batch'), { matches, dry_run: true }),
  })
}

// Adds the matches that are not there yet, all or none.
export function useImportMatches() {
  return useMatchMutation((matches: NewMatch[], url) =>
    api.post<ImportedMatch[]>(url('/matches/batch'), { matches }),
  )
}

export type MatchChange = { id: number } & Record<string, string | number | null>

// Changes several matches that have not started, all or none.
export function useUpdateMatches() {
  return useMatchMutation((matches: MatchChange[], url) => api.put<null>(url('/matches/batch'), { matches }))
}

export function useDeleteMatch() {
  return useMatchMutation((id: number, url) => api.delete(url(`/matches/${id}`)))
}

export type PoolAttributes = Pick<Pool, 'tournament' | 'name' | 'rewarded_positions'>

// Adds a pool, or changes the one with the given id. It may change the default, so
// everything cached may be about another pool now.
export function useSavePool(id?: number) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (attributes: PoolAttributes) =>
      id === undefined ? api.post<Pool>('/pools', attributes) : api.put<Pool>(`/pools/${id}`, attributes),
    onSuccess: () => qc.invalidateQueries(),
  })
}

// Deletes a pool in which nobody has placed a bet.
export function useDeletePool() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: number) => api.delete(`/pools/${id}`),
    onSettled: () => qc.invalidateQueries(),
  })
}

// Adds an account for a new person and, if given, lets them play in a pool.
export function useCreateInvitation() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ username, poolId }: { username: string; poolId?: number }) =>
      api.post<InvitationCreated>(poolScope(poolId?.toString()).api('/users'), {
        username,
        to_pool: poolId !== undefined,
      }),
    onSuccess: () => void invalidateParticipants(qc),
  })
}

export function useResendInvitation() {
  const pool = usePoolScope()
  return useMutation({
    mutationFn: (id: number) => api.post<InvitationCreated>(pool.api(`/users/${id}/resend-invitation`)),
  })
}

// Participants appear on the list of users, in the ranking, in the summaries and at the matches.
function invalidateParticipants(qc: QueryClient) {
  return Promise.all(
    [queryKeys.users, queryKeys.ranking, queryKeys.pools, queryKeys.matches].map((queryKey) => qc.invalidateQueries({ queryKey })),
  )
}

export function useSetFin() {
  const qc = useQueryClient()
  const pool = usePoolScope()
  return useMutation({
    mutationFn: ({ id, fin }: { id: number; fin: boolean }) =>
      api.patch<User>(pool.api(`/users/${id}/fin`), { fin }),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.users }),
  })
}

// Adds someone who has an account to a pool, or removes them from it.
export function useSetPlayer(poolId: number) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, plays }: { id: number; plays: boolean }) => {
      const path = poolScope(String(poolId)).api(`/users/${id}/participation`)
      return plays ? api.put<User>(path) : api.delete<User>(path)
    },
    // Even after a failure, as they may have placed a bet in the meantime.
    onSettled: () => void invalidateParticipants(qc),
  })
}

// Adds everyone from another pool to the one in scope.
export function useAddPlayersOf() {
  const qc = useQueryClient()
  const pool = usePoolScope()
  return useMutation({
    mutationFn: (from: number) => api.post<{ added: number }>(pool.api('/users/add-players'), { from }),
    onSuccess: () => void invalidateParticipants(qc),
  })
}

// Issues links for all players of the pool in scope who have no password yet.
export function useInvitationLinks() {
  const qc = useQueryClient()
  const pool = usePoolScope()
  return useMutation({
    mutationFn: () => api.post<InvitationLink[]>(pool.api('/users/invitation-links')),
    // Some may have set a password in the meantime.
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.users }),
  })
}

export type Roles = Pick<User, 'inviter' | 'scorekeeper'>

export function useChangeRoles() {
  const qc = useQueryClient()
  const pool = usePoolScope()
  return useMutation({
    mutationFn: ({ id, roles }: { id: number; roles: Partial<Roles> }) =>
      api.put<User>(pool.api(`/users/${id}/roles`), roles),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.users }),
  })
}

export function useDeleteUser() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: number) => api.delete(`/users/${id}`),
    onSuccess: () => void invalidateParticipants(qc),
  })
}

// ── Merging accounts, for admins ──────────────────────────────────────────────
export function useMergePlan(id: number, other: number | null) {
  return useQuery({
    queryKey: ['merges', 'plan', id, other],
    queryFn: () => api.get<MergePlan>(`/users/${id}/merge-plan?with=${other}`),
    enabled: other !== null,
    retry: false,
    // It is about to be confirmed.
    staleTime: 0,
  })
}

export function useLatestMerge(id: number) {
  return useQuery({
    queryKey: ['merges', 'latest', id],
    queryFn: () => api.get<AccountMerge | null>(`/users/${id}/merges/latest`),
  })
}

type Account = { id: number; username: string }

// Usernames show up everywhere, so nothing that was read before stays valid.
export function useMergeAccounts() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ kept, removed }: { kept: number; removed: number }) =>
      api.post<Account>(`/users/${kept}/merges`, { removed }),
    onSuccess: () => void qc.invalidateQueries(),
    // The accounts may have changed since the plan was made.
    onError: () => void qc.invalidateQueries({ queryKey: ['merges', 'plan'] }),
  })
}

// Resolves to the account that was restored.
export function useUndoMerge(id: number) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (merge: number) => api.delete<Account>(`/users/${id}/merges/${merge}`),
    onSuccess: () => void qc.invalidateQueries(),
    // Someone else may have undone it already.
    onError: () => void qc.invalidateQueries({ queryKey: ['merges', 'latest', id] }),
  })
}
