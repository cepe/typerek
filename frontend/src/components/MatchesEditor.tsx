import { memo, useCallback, useState, type FormEvent } from 'react'
import { apiErrorMessage } from '@/api/client'
import { useMatches, useUpdateMatches, type MatchChange } from '@/api/hooks'
import type { Match } from '@/api/types'
import Alert from '@/components/Alert'
import { ErrorBox, Loading } from '@/components/Status'
import { BET_TYPES } from '@/lib/bets'
import { toDateTimeLocalValue } from '@/lib/format'
import { isPolishTime } from '@/lib/schedule'
import { matchCountLabel } from '@/lib/teams'

const TEXT_FIELDS = ['team_a', 'team_b', 'start'] as const
type Field = (typeof TEXT_FIELDS)[number] | (typeof BET_TYPES)[number][0]
// The contents of the fields that were changed.
type Edits = Partial<Record<Field, string>>

function original(match: Match, field: Field): string {
  if (field === 'start') return toDateTimeLocalValue(match.start)
  if (field === 'team_a' || field === 'team_b') return match[field]
  return match.odds[field]?.toString() ?? ''
}

// Empty for a date that is not complete, which the form does not let through.
function toISO(value: string): string {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? '' : date.toISOString()
}

// Only what was changed, so as not to undo what someone else does in the meantime.
export function changeOf(match: Match, edits: Edits): MatchChange | null {
  const change: MatchChange = { id: match.id }
  for (const [field, value] of Object.entries(edits) as [Field, string][]) {
    if (value === original(match, field)) continue
    if (field === 'start') change.start = toISO(value)
    else if (field === 'team_a' || field === 'team_b') change[field] = value.trim()
    else change[field] = value === '' ? null : Number(value)
  }
  return Object.keys(change).length > 1 ? change : null
}

const Row = memo(function Row({ match, edits, onEdit }: {
  match: Match
  edits: Edits | undefined
  onEdit: (id: number, field: Field, value: string) => void
}) {
  const label = `${match.team_a} – ${match.team_b}`
  const input = (field: Field, name: string) => ({
    'aria-label': `${name}, ${label}`,
    value: edits?.[field] ?? original(match, field),
    onChange: (event: { target: { value: string } }) => onEdit(match.id, field, event.target.value),
  })
  return (
    <li className={`grid gap-2 px-4 py-3 lg:grid-cols-[13rem_1fr_24rem]${edits && changeOf(match, edits) ? ' bg-highlight/70' : ''}`}>
      <input type="datetime-local" required max="9999-12-31T23:59" className="field" {...input('start', 'Data')} />
      <div className="grid grid-cols-2 gap-2">
        <input className="field" required autoCapitalize="none" {...input('team_a', 'Drużyna 1')} />
        <input className="field" required autoCapitalize="none" {...input('team_b', 'Drużyna 2')} />
      </div>
      <div className="grid grid-cols-6 gap-1">
        {BET_TYPES.map(([type, name]) => (
          <input
            key={type}
            type="number"
            step="any"
            min="0"
            placeholder={name}
            className="field px-1 text-center text-sm"
            {...input(type, `Kurs ${name}`)}
          />
        ))}
      </div>
    </li>
  )
})

// Teams, times and odds of all matches that have not started, on one page.
export default function MatchesEditor() {
  const { data, isLoading, refetch } = useMatches()
  const save = useUpdateMatches()
  const [edits, setEdits] = useState<Record<number, Edits>>({})
  const [saved, setSaved] = useState(0)
  const [saving, setSaving] = useState(false)

  const onEdit = useCallback((id: number, field: Field, value: string) => {
    setSaved(0)
    setEdits((all) => ({ ...all, [id]: { ...all[id], [field]: value } }))
  }, [])

  if (isLoading) return <Loading />
  if (!data) return <ErrorBox />

  const matches = data.not_finished.filter(({ started }) => !started)
  const changes = matches.flatMap((match) => changeOf(match, edits[match.id] ?? {}) ?? [])

  const onSubmit = async (event: FormEvent) => {
    event.preventDefault()
    setSaving(true)
    try {
      await save.mutateAsync(changes)
      setSaved(changes.length)
      // Until the new values are here, the fields would show the old ones again.
      if (!(await refetch()).isError) setEdits({})
    } catch {
      // A match may have started in the meantime. Without it the rest can be saved. Not waited
      // for, as it takes until the connection is back.
      void refetch()
    } finally {
      setSaving(false)
    }
  }

  if (matches.length === 0) {
    return <div className="card card-body text-center text-muted">Brak meczów, które się jeszcze nie zaczęły</div>
  }
  return (
    <form onSubmit={onSubmit}>
      {save.isError && (
        <Alert kind="alert" onClose={() => save.reset()}>
          {apiErrorMessage(save.error)} Nic nie zostało zapisane. Jeśli któryś mecz już się zaczął, zniknie z listy, a resztę zmian możesz zapisać ponownie.
        </Alert>
      )}
      {saved > 0 && (
        <Alert kind="notice" onClose={() => setSaved(0)}>Zapisano: {matchCountLabel(saved)}.</Alert>
      )}
      <p className="mb-3 text-sm text-muted">
        Mecze, które się jeszcze nie zaczęły. Kursy w kolejności 1, X, 2, 1X, X2, 12. Oddane typy zostają.
        {!matches.every(({ start }) => isPolishTime(start)) && ' Godziny są w Twojej strefie czasowej, nie w polskiej.'}
      </p>
      {/* Whatever was typed while saving would be lost. */}
      <fieldset disabled={saving} className="min-w-0">
        <ul className="card divide-y divide-line/60">
          {matches.map((match) => (
            <Row key={match.id} match={match} edits={edits[match.id]} onEdit={onEdit} />
          ))}
        </ul>
      </fieldset>
      <div className="sticky bottom-20 mt-4 flex justify-end lg:bottom-4">
        <button type="submit" className="btn btn-brand shadow-lg" disabled={changes.length === 0 || saving}>
          {saving ? 'Zapisuję…' : changes.length === 0 ? 'Brak zmian' : `Zapisz ${matchCountLabel(changes.length)}`}
        </button>
      </div>
    </form>
  )
}
