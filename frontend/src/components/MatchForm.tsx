import { useState, type FormEvent } from 'react'
import { useNavigate } from 'react-router-dom'
import { apiErrorMessage } from '@/api/client'
import type { BetType, MatchDetail } from '@/api/types'
import Alert from '@/components/Alert'
import PoolLink from '@/components/PoolLink'
import { BET_TYPES } from '@/lib/bets'
import { toDateTimeLocalValue } from '@/lib/format'
import { usePoolScope } from '@/lib/pool'

const oddsString = (value: number | null | undefined) => (value == null ? '' : String(value))

interface MatchFormProps {
  // The match to edit; omitted when adding a new one.
  match?: MatchDetail
  onSave: (attributes: Record<string, unknown>) => Promise<unknown>
}

// Team names are always editable; odds + start lock once the match has started; the
// result locks until it has started.
export default function MatchForm({ match, onSave }: MatchFormProps) {
  const navigate = useNavigate()
  const { path } = usePoolScope()
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const [teamA, setTeamA] = useState(match?.team_a ?? '')
  const [teamB, setTeamB] = useState(match?.team_b ?? '')
  const [start, setStart] = useState(match ? toDateTimeLocalValue(match.start) : '')
  const [odds, setOdds] = useState<Record<BetType, string>>({
    win_a: oddsString(match?.odds.win_a),
    tie: oddsString(match?.odds.tie),
    win_b: oddsString(match?.odds.win_b),
    win_tie_a: oddsString(match?.odds.win_tie_a),
    win_tie_b: oddsString(match?.odds.win_tie_b),
    not_tie: oddsString(match?.odds.not_tie),
  })
  // As the form was opened: the match may be refetched while it is being edited.
  const [initialResult] = useState([match?.result_a?.toString() ?? '', match?.result_b?.toString() ?? ''])
  const [resultA, setResultA] = useState(initialResult[0])
  const [resultB, setResultB] = useState(initialResult[1])

  const oddsLocked = match?.started ?? false
  const resultLocked = !oddsLocked

  const onSubmit = async (event: FormEvent) => {
    event.preventDefault()
    setError(null)
    setSaving(true)

    // Only send the fields the corresponding section allows editing.
    const attributes: Record<string, unknown> = { team_a: teamA, team_b: teamB }
    if (!oddsLocked) {
      for (const [key] of BET_TYPES) {
        attributes[key] = odds[key] === '' ? null : Number(odds[key])
      }
      attributes.start = new Date(start).toISOString()
    }
    // Untouched, it might overwrite what someone else has entered in the meantime.
    if (!resultLocked && (resultA !== initialResult[0] || resultB !== initialResult[1])) {
      attributes.result_a = resultA === '' ? null : Number(resultA)
      attributes.result_b = resultB === '' ? null : Number(resultB)
    }

    try {
      await onSave(attributes)
      navigate(path('/matches'))
    } catch (err) {
      setError(apiErrorMessage(err))
      setSaving(false)
    }
  }

  return (
    <form onSubmit={onSubmit}>
      {error && (
        <Alert kind="alert" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      <div className="space-y-5">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label className="label" htmlFor="team_a">Drużyna 1</label>
            <input id="team_a" className="field" autoCapitalize="none" value={teamA} onChange={(e) => setTeamA(e.target.value)} />
          </div>
          <div>
            <label className="label" htmlFor="team_b">Drużyna 2</label>
            <input id="team_b" className="field" autoCapitalize="none" value={teamB} onChange={(e) => setTeamB(e.target.value)} />
          </div>
        </div>

        <div>
          <span className="label">Kursy</span>
          <div className="grid grid-cols-3 gap-3 sm:grid-cols-6">
            {BET_TYPES.map(([key, label]) => (
              <div key={key}>
                <label className="mb-1 block text-center text-xs font-bold text-muted" htmlFor={`odds-${key}`}>
                  {label}
                </label>
                <input
                  id={`odds-${key}`}
                  type="number"
                  step="0.01"
                  min="0"
                  className="field text-center"
                  disabled={oddsLocked}
                  value={odds[key]}
                  onChange={(e) => setOdds((prev) => ({ ...prev, [key]: e.target.value }))}
                />
              </div>
            ))}
          </div>
        </div>

        <div>
          <label className="label" htmlFor="start">Data rozpoczęcia</label>
          <input
            id="start"
            type="datetime-local"
            className="field mr-1 inline-block w-auto"
            required
            disabled={oddsLocked}
            value={start}
            onChange={(e) => setStart(e.target.value)}
          />
        </div>

        {match && (
          <>
            <hr className="border-line" />

            <div>
              <span className="label">Wynik</span>
              <div className="grid grid-cols-2 gap-3 sm:max-w-xs">
                <div>
                  <label className="mb-1 block text-center text-xs font-bold text-muted" htmlFor="result_a">Drużyna 1</label>
                  <input
                    id="result_a"
                    type="number"
                    step="1"
                    min="0"
                    className="field text-center"
                    disabled={resultLocked}
                    value={resultA}
                    onChange={(e) => setResultA(e.target.value)}
                  />
                </div>
                <div>
                  <label className="mb-1 block text-center text-xs font-bold text-muted" htmlFor="result_b">Drużyna 2</label>
                  <input
                    id="result_b"
                    type="number"
                    step="1"
                    min="0"
                    className="field text-center"
                    disabled={resultLocked}
                    value={resultB}
                    onChange={(e) => setResultB(e.target.value)}
                  />
                </div>
              </div>
            </div>
          </>
        )}

        <div className="flex justify-end gap-2">
          <PoolLink to="/matches" className="btn btn-ghost">Anuluj</PoolLink>
          <button type="submit" className="btn btn-brand" disabled={saving}>
            {saving ? 'Zapisuję…' : 'Zapisz'}
          </button>
        </div>
      </div>
    </form>
  )
}
