import { useState } from 'react'
import { apiErrorMessage } from '@/api/client'
import { useImportMatches, useScheduleCheck } from '@/api/hooks'
import type { ImportedMatch } from '@/api/types'
import Alert from '@/components/Alert'
import Flag from '@/components/Flag'
import { BET_TYPES } from '@/lib/bets'
import { formatDateLong, formatTime, formattedOdds, groupByDay } from '@/lib/format'
import { isPolishTime, parseSchedule, teamsWithoutFlag, type NewMatch, type ScheduleProblem } from '@/lib/schedule'
import { matchCountLabel } from '@/lib/teams'

const EXAMPLE = `2028-06-09 21:00; Polska; Niemcy
2028-06-10 18:00; Włochy; Dania; 2.60; 3.10; 2.90
2028-07-01 21:00; ?; ?`

const NOTES: Record<ImportedMatch, string | null> = {
  new: null,
  existing: 'już jest, pominięty',
  slot_taken: 'o tej porze jest już mecz „?”. Jeśli to ten, uzupełnij go w zakładce „Edytuj”',
  other_time: 'te drużyny mają już mecz o innej porze. Jeśli został przełożony, zmień go w zakładce „Edytuj”',
}

// Whether to add a match that may be there already is for the viewer to say.
type Row = { match: NewMatch; status: ImportedMatch; add: boolean }

function Preview({ rows, onToggle }: { rows: Row[]; onToggle: (row: Row) => void }) {
  const sorted = rows
    .map((row) => ({ start: row.match.start, row }))
    .sort((a, b) => a.start.localeCompare(b.start))
  const added = rows.filter(({ add }) => add).map(({ match }) => match)
  const withoutFlag = teamsWithoutFlag(added)
  const started = added.filter(({ start }) => new Date(start) < new Date()).length
  return (
    <>
      {withoutFlag.length > 0 && (
        <Alert kind="alert">Drużyny bez flagi, sprawdź pisownię: {withoutFlag.join(', ')}</Alert>
      )}
      {started > 0 && (
        <Alert kind="alert">Mecze z datą w przeszłości: {started}. Nikt już ich nie obstawi.</Alert>
      )}
      {!rows.every(({ match }) => isPolishTime(match.start)) && (
        <p className="text-sm text-muted">Godziny poniżej są w Twojej strefie czasowej, nie w polskiej.</p>
      )}
      <div className="space-y-3">
        {groupByDay(sorted).map((day) => (
          <section key={day.start}>
            <h3 className="mb-1 text-sm font-bold text-muted">{formatDateLong(day.start)}</h3>
            <ul className="divide-y divide-line/60 rounded-lg border border-line">
              {day.items.map(({ row }, index) => {
                const { match, status, add } = row
                return (
                  <li key={index} className={`px-3 py-2 text-sm${status === 'existing' ? ' opacity-60' : ''}`}>
                    <span className="mr-2 tabular-nums text-muted">{formatTime(match.start)}</span>
                    <Flag team={match.team_a} /> {match.team_a} – <Flag team={match.team_b} /> {match.team_b}
                    {BET_TYPES.some(([type]) => match[type] !== undefined) && (
                      <span className="ml-2 text-xs tabular-nums text-muted">
                        {BET_TYPES.map(([type]) => formattedOdds(match[type])).join(' / ')}
                      </span>
                    )}
                    {NOTES[status] && (
                      <span className={`block text-xs ${status === 'existing' ? 'text-muted' : 'font-semibold text-danger'}`}>
                        {NOTES[status]}
                      </span>
                    )}
                    {(status === 'slot_taken' || status === 'other_time') && (
                      <label className="mt-1 flex items-center gap-2 text-xs">
                        <input type="checkbox" checked={add} onChange={() => onToggle(row)} />
                        To inny mecz, dodaj go
                      </label>
                    )}
                  </li>
                )
              })}
            </ul>
          </section>
        ))}
      </div>
    </>
  )
}

// Adds a schedule pasted as text, after showing how it was understood.
export default function ScheduleImport() {
  const check = useScheduleCheck()
  const add = useImportMatches()
  const [text, setText] = useState('')
  const [problems, setProblems] = useState<ScheduleProblem[]>([])
  const [rows, setRows] = useState<Row[] | null>(null)

  const onChange = (value: string) => {
    setText(value)
    setProblems([])
    setRows(null)
    check.reset()
    add.reset()
  }

  const onCheck = () => {
    const schedule = parseSchedule(text)
    setProblems(schedule.problems)
    if (schedule.problems.length > 0 || schedule.matches.length === 0) return
    check.mutate(schedule.matches, {
      onSuccess: (statuses) => setRows(schedule.matches.map((match, index) => ({ match, status: statuses[index], add: statuses[index] === 'new' }))),
    })
  }

  const onAdd = () => {
    if (!rows) return
    // Those already there are sent too, as the server compares the schedule as a whole.
    add.mutate(rows.filter((row) => row.add || row.status === 'existing').map(({ match }) => match), {
      onSuccess: () => {
        setText('')
        setRows(null)
      },
    })
  }

  const fresh = rows?.filter(({ add }) => add).length ?? 0
  const error = check.error ?? add.error
  return (
    <div className="space-y-4">
      {add.data && (
        <Alert kind="notice" onClose={() => add.reset()}>
          Dodano: {matchCountLabel(add.data.filter((status) => status !== 'existing').length)}.
        </Alert>
      )}
      {error && <Alert kind="alert">{apiErrorMessage(error)}</Alert>}
      <div>
        <label className="label" htmlFor="schedule">Terminarz</label>
        <p id="schedule-help" className="mb-2 text-sm text-muted">
          Jeden mecz w linii: data i godzina w Polsce, drużyny i ewentualnie kursy w kolejności 1, X, 2, 1X, X2, 12.
          Nieznaną drużynę wpisz jako „?”. Mecze, które już są, zostaną pominięte.
        </p>
        <textarea
          id="schedule"
          aria-describedby="schedule-help"
          className="field font-mono text-sm"
          rows={12}
          spellCheck={false}
          placeholder={EXAMPLE}
          value={text}
          onChange={(event) => onChange(event.target.value)}
        />
      </div>
      {problems.length > 0 && (
        <div role="alert" className="rounded-lg bg-danger-tint px-4 py-3 text-sm text-danger">
          <p className="font-semibold">Popraw te linie:</p>
          <ul>
            {problems.map(({ line, message }) => (
              <li key={line}>Linia {line}: {message}</li>
            ))}
          </ul>
        </div>
      )}
      {rows && (
        <Preview
          rows={rows}
          onToggle={(toggled) => setRows(rows.map((row) => (row === toggled ? { ...row, add: !row.add } : row)))}
        />
      )}
      <div className="flex justify-end">
        {rows ? (
          <button type="button" className="btn btn-brand" disabled={fresh === 0 || add.isPending} onClick={onAdd}>
            {add.isPending ? 'Dodaję…' : fresh === 0 ? 'Nic do dodania' : `Dodaj ${matchCountLabel(fresh)}`}
          </button>
        ) : (
          <button type="button" className="btn btn-brand" disabled={!text.trim() || check.isPending} onClick={onCheck}>
            Sprawdź
          </button>
        )}
      </div>
    </div>
  )
}
