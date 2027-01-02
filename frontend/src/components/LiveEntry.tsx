import { apiErrorMessage } from '@/api/client'
import { useSetLiveScore, useUpdateMatch } from '@/api/hooks'
import type { MatchDetail } from '@/api/types'
import Alert from '@/components/Alert'
import { formatTime } from '@/lib/format'

// Reporting a match in progress, for those who enter results. Every tap is saved at once and
// counts for nothing; finishing the match is a separate, confirmed step.
export default function LiveEntry({ match }: { match: MatchDetail }) {
  const setLive = useSetLiveScore(match.id)
  const finish = useUpdateMatch(match.id)
  const { live } = match
  const pending = setLive.isPending || finish.isPending
  const error = setLive.error ?? finish.error

  const onFinish = () => {
    if (!live) return
    const score = `${match.team_a} ${live.result_a}:${live.result_b} ${match.team_b}`
    const question = `Zapisać wynik końcowy ${score}? Liczy się wynik z regulaminowego czasu gry, bez dogrywki i karnych. Ranking zostanie przeliczony, a gracze dostaną powiadomienie.`
    if (window.confirm(question)) finish.mutate({ result_a: live.result_a, result_b: live.result_b })
  }

  const onRemove = () => {
    if (!live) return
    const score = `${match.team_a} ${live.result_a}:${live.result_b} ${match.team_b}`
    if (window.confirm(`Usunąć wynik live ${score}? Mecz przestanie się liczyć w tabeli live.`)) setLive.mutate(null)
  }

  const teams = [
    ['result_a', match.team_a],
    ['result_b', match.team_b],
  ] as const

  return (
    <section className="card card-body space-y-3">
      {error && (
        <Alert kind="alert" onClose={() => (setLive.reset(), finish.reset())}>
          {apiErrorMessage(error)}
        </Alert>
      )}
      <div className="space-y-3 rounded-xl border-2 border-dashed border-live/50 bg-live-tint p-3">
        <h3 className="text-base text-live">Wynik live</h3>
        <p className="text-xs font-semibold text-ink">
          Liczy się wynik z regulaminowego czasu gry, bez dogrywki i karnych.
        </p>
        {live ? (
          <>
            {teams.map(([side, team]) => (
              <div key={side} className="flex items-center gap-2">
                <span className="flex-1 truncate font-bold text-ink">{team}</span>
                {([-1, 1] as const).map((step) => (
                  <button
                    key={step}
                    type="button"
                    className={`h-12 w-12 rounded-lg border border-live/50 bg-raised text-2xl font-bold text-live disabled:opacity-40 ${
                      step === 1 ? 'order-2' : ''
                    }`}
                    aria-label={`${step === 1 ? 'Dodaj' : 'Odejmij'} gola: ${team}`}
                    disabled={pending || live[side] + step < 0}
                    onClick={() =>
                      setLive.mutate({
                        result_a: live.result_a,
                        result_b: live.result_b,
                        [side]: live[side] + step,
                      })
                    }
                  >
                    {step === 1 ? '+' : '−'}
                  </button>
                ))}
                <span className="order-1 w-9 text-center text-2xl font-bold tabular-nums text-ink">{live[side]}</span>
              </div>
            ))}
            <p className="text-xs text-muted">Zapisuje się od razu. Bez powiadomień, punkty się nie zmieniają.</p>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted">
              <span>
                Ostatnia zmiana: {live.updated_by && `${live.updated_by}, `}
                {formatTime(live.updated_at)}
              </span>
              <button type="button" className="underline" disabled={pending} onClick={onRemove}>
                Usuń wynik live
              </button>
            </div>
          </>
        ) : (
          <>
            <p className="text-sm text-ink">Jeszcze nie ma wyniku.</p>
            <button
              type="button"
              className="btn btn-block bg-live py-3 text-white dark:text-surface"
              disabled={pending}
              onClick={() => setLive.mutate({ result_a: 0, result_b: 0 })}
            >
              Ustaw 0 : 0
            </button>
            <p className="text-xs text-muted">Od tej chwili mecz liczy się w tabeli live.</p>
          </>
        )}
      </div>
      {live && (
        <button type="button" className="btn btn-outline btn-block py-3" disabled={pending} onClick={onFinish}>
          Zakończ mecz wynikiem {live.result_a}:{live.result_b}
        </button>
      )}
    </section>
  )
}
