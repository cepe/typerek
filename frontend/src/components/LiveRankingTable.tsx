import { Fragment } from 'react'
import type { LiveRanking } from '@/api/types'
import { useAuth } from '@/auth/AuthContext'
import PoolLink from '@/components/PoolLink'
import { BET_TYPES } from '@/lib/bets'
import { awaitsResult, formatTime, pointsDisplay } from '@/lib/format'
import { positionBadgeClass } from '@/lib/positionBadge'

const betLabel = Object.fromEntries(BET_TYPES)

// Fits a tile and the narrow column under a player's name on a phone.
const shortName = (match: { team_a: string; team_b: string }) =>
  `${match.team_a.slice(0, 3)}–${match.team_b.slice(0, 3)}`

// One player's bet on a match and, only if it would score, the points.
function Bet({ bet }: { bet: LiveRanking['entries'][number]['bets'][number] }) {
  if (!bet.result) return <span className="text-muted">brak typu</span>
  const hit = bet.points > 0
  return (
    <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
      <span className={`rounded px-1.5 py-0.5 text-xs ${hit ? 'bg-live-tint text-live' : 'bg-surface text-muted'}`}>
        typ {betLabel[bet.result]}
      </span>
      {hit && <span className="font-bold text-live">+{pointsDisplay(bet.points)}</span>}
    </span>
  )
}

// The ranking as it will be if the matches in progress end with their live scores.
export default function LiveRankingTable({ ranking, rewarded }: { ranking: LiveRanking; rewarded: number }) {
  const { user } = useAuth()
  const scored = ranking.matches.flatMap((match, index) => (match.live ? [{ ...match, live: match.live, index }] : []))
  const lastInPrize = ranking.entries.reduce((last, entry, i) => (entry.position <= rewarded ? i : last), -1)

  return (
    <div className="space-y-4">
      <section className="space-y-3 rounded-xl bg-live-tint p-4">
        <p className="text-sm text-ink">
          <strong>Tabela live:</strong> ranking, jeśli mecze skończą się tymi wynikami. Plus to punkty za mecz, strzałka
          to zmiana miejsca.{scored.length < ranking.matches.length && ' Mecze bez wyniku się nie liczą.'}
        </p>
        <ul className="flex flex-wrap gap-2">
          {ranking.matches.map((match) => {
            const score = match.live ? `${match.live.result_a}:${match.live.result_b}` : '–:–'
            const waiting = awaitsResult(match.start)
            return (
              <li key={match.id}>
                <PoolLink
                  to={`/matches/${match.id}`}
                  aria-label={`${match.team_a} – ${match.team_b}, ${match.live ? `wynik live ${score}` : 'bez wyniku'}${waiting ? ', czeka na wynik końcowy' : ''}`}
                  title={`${match.team_a} – ${match.team_b}${match.live ? `, wynik wpisany ${formatTime(match.live.updated_at)}` : ''}`}
                  className={`flex items-center gap-2 whitespace-nowrap rounded-lg border-2 px-2.5 py-1 text-sm ${
                    match.live
                      ? 'border-dashed border-live/50 bg-raised text-live'
                      : 'border-amber-500 bg-highlight text-highlight-fg'
                  }`}
                >
                  <span className="text-ink">{shortName(match)}</span>
                  <span className="font-bold tabular-nums">{score}</span>
                  {waiting && <span className="text-xs">czeka na wynik</span>}
                </PoolLink>
              </li>
            )
          })}
        </ul>
      </section>

      <div className="overflow-hidden rounded-xl border-2 border-dashed border-live/50 bg-raised">
        <table className="w-full">
          <thead className="hidden border-b border-line text-xs text-muted sm:table-header-group">
            <tr>
              <th scope="col" className="px-3 py-2 text-left">Miejsce</th>
              <th scope="col" className="px-3 py-2 text-left">Gracz</th>
              {scored.map((match) => (
                <th key={match.id} scope="col" className="px-3 py-2 text-center text-live">
                  {match.team_a} – {match.team_b} {match.live.result_a}:{match.live.result_b}
                </th>
              ))}
              <th scope="col" className="px-3 py-2 text-right">Punkty</th>
            </tr>
          </thead>
          <tbody>
            {ranking.entries.map((entry, i) => {
              const me = entry.user.id === user?.id
              const delta = entry.current_position - entry.position
              return (
                <Fragment key={entry.user.id}>
                  <tr className={`border-b border-line/60 ${me ? 'bg-brand-tint' : ''}`}>
                    <td className="w-px whitespace-nowrap py-2 pl-3 pr-1">
                      <span className="flex items-center gap-1">
                        <span
                          className={`flex h-8 w-8 items-center justify-center rounded-full text-sm font-bold ${positionBadgeClass(entry.position, rewarded)}`}
                        >
                          {entry.position}
                        </span>
                        <span
                          className={`w-6 text-center text-xs font-semibold ${
                            delta > 0 ? 'text-emerald-600' : delta < 0 ? 'text-red-500' : 'text-muted/50'
                          }`}
                        >
                          {delta === 0 ? '–' : `${delta > 0 ? '▲' : '▼'}${Math.abs(delta)}`}
                        </span>
                      </span>
                    </td>
                    <th scope="row" className="px-2 py-2 text-left font-medium">
                      <PoolLink to={`/users/${entry.user.id}`} className="text-ink hover:text-brand">
                        {entry.user.username}
                      </PoolLink>
                      {me && <span className="ml-1 text-xs font-normal text-brand">(Ty)</span>}
                      {/* On a phone the matches are listed under the name instead of in columns. */}
                      <span className="mt-1 block space-y-1 text-xs font-normal sm:hidden">
                        {scored.map((match) => (
                          <span key={match.id} className="flex items-center gap-1.5">
                            <span className="w-14 text-muted">{shortName(match)}</span>
                            <Bet bet={entry.bets[match.index]} />
                          </span>
                        ))}
                      </span>
                    </th>
                    {scored.map((match) => (
                      <td key={match.id} className="hidden px-3 py-2 text-center sm:table-cell">
                        <Bet bet={entry.bets[match.index]} />
                      </td>
                    ))}
                    <td className="whitespace-nowrap py-2 pl-2 pr-3 text-right text-base font-bold tabular-nums text-live">
                      {pointsDisplay(entry.points)}
                    </td>
                  </tr>
                  {i === lastInPrize && i < ranking.entries.length - 1 && (
                    <tr>
                      {/* Wider than any table, to span whichever columns are shown. */}
                      <td colSpan={3 + scored.length} className="bg-highlight px-4 py-1.5 text-xs font-semibold uppercase text-highlight-fg">
                        Strefa nagród
                      </td>
                    </tr>
                  )}
                </Fragment>
              )
            })}
          </tbody>
        </table>
      </div>
    </div>
  )
}
