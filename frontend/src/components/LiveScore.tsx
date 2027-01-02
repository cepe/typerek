import { winningBets } from '@/lib/bets'
import { awaitsResult, formattedScore, pointsDisplay } from '@/lib/format'
import type { Match } from '@/api/types'

// Three states of a score are told apart by colour, border and words: not started (gray),
// in progress with nothing reported (amber, solid) and reported live (violet, dashed).
export function ScoreBox({ match, started, large }: { match: Match; started: boolean; large?: boolean }) {
  const size = large ? 'px-4 py-2 text-2xl' : 'px-2 py-1 text-sm'
  const state = match.finished
    ? 'border-surface bg-surface text-ink'
    : match.live
      ? 'border-dashed border-live/50 bg-live-tint text-live'
      : started
        ? 'border-amber-500 bg-raised text-highlight-fg'
        : 'border-surface bg-surface text-ink'
  return (
    <span className={`shrink-0 rounded-lg border-2 font-bold tabular-nums ${size} ${state}`}>
      {match.live
        ? formattedScore(match.live.result_a, match.live.result_b)
        : formattedScore(match.result_a, match.result_b)}
    </span>
  )
}

export function StatePill({ match }: { match: Match }) {
  const live = match.live != null
  const over = awaitsResult(match.start)
  return (
    <span
      className={`inline-flex items-center gap-1.5 whitespace-nowrap rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
        live ? 'bg-live-tint text-live' : 'bg-highlight text-highlight-fg'
      }`}
    >
      <span
        className={`h-2 w-2 rounded-full ${over ? '' : 'motion-safe:animate-pulse'} ${live ? 'bg-live' : 'bg-amber-500'}`}
        aria-hidden="true"
      />
      {over
        ? live
          ? 'WYNIK LIVE · CZEKA NA KOŃCOWY'
          : 'CZEKA NA WYNIK'
        : live
          ? 'WYNIK LIVE'
          : 'TRWA · BEZ WYNIKU'}
    </span>
  )
}

// What the viewer's bet would score if the match ended as it stands.
export function LivePick({ match }: { match: Match }) {
  const { live, my_answer: bet } = match
  if (!live || !bet) return null
  const points = winningBets(live.result_a, live.result_b).includes(bet) ? (match.odds[bet] ?? 0) : 0
  return (
    <span className="text-xs text-muted">
      {points > 0 ? `Teraz trafiasz: +${pointsDisplay(points)} pkt` : 'Teraz nie trafiasz'}
    </span>
  )
}
