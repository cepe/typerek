import { useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { useHallOfFame, usePools } from '@/api/hooks'
import type { HallOfFameEntry, Pool } from '@/api/types'
import { useAuth } from '@/auth/AuthContext'
import PoolForm from '@/components/PoolForm'
import RankBadge from '@/components/RankBadge'
import { ErrorBox, Loading } from '@/components/Status'
import { pointsDisplay } from '@/lib/format'
import { poolTitle } from '@/lib/pool'
import { matchCountLabel } from '@/lib/teams'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

function Podium({ pool }: { pool: Pool }) {
  if (pool.podium.length === 0) {
    return <p className="card-body text-sm text-muted">Jeszcze przed pierwszym rozstrzygnięciem</p>
  }
  return (
    <ol className="divide-y divide-line/60">
      {pool.podium.map((entry) => (
        <li key={entry.user.id} className="flex items-center gap-3 px-4 py-2 sm:px-5">
          <RankBadge position={entry.position} />
          <Link
            to={`/pools/${pool.id}/users/${entry.user.id}`}
            className="flex-1 truncate font-medium text-ink hover:text-brand"
          >
            {entry.user.username}
          </Link>
          <span className="font-bold tabular-nums text-ink">
            {pointsDisplay(entry.points)} <span className="text-xs font-normal text-muted">pkt</span>
          </span>
        </li>
      ))}
    </ol>
  )
}

function PoolCard({ pool, onEdit }: { pool: Pool; onEdit?: () => void }) {
  return (
    <section className="card overflow-hidden">
      <div className="card-header">
        <Link to={`/pools/${pool.id}/ranking`} className="text-base font-bold text-ink hover:text-brand">
          {poolTitle(pool)}
        </Link>
        <span className="flex items-center gap-2 text-xs text-muted">
          {matchCountLabel(pool.matches)} · graczy: {pool.players}
          {onEdit && (
            <button type="button" className="hover:text-brand" onClick={onEdit} aria-label={`Edytuj ${poolTitle(pool)}`}>
              <i className="fas fa-pencil" aria-hidden="true" />
            </button>
          )}
        </span>
      </div>
      <Podium pool={pool} />
    </section>
  )
}

function Editions() {
  const { isAdmin } = useAuth()
  const { data, isLoading, isError } = usePools()
  // The pool being edited, or 'new'.
  const [form, setForm] = useState<Pool | 'new' | null>(null)
  if (isLoading) return <Loading />
  if (isError || !data) return <ErrorBox />
  return (
    <>
      {isAdmin && form === null && (
        <button type="button" className="btn btn-outline btn-sm mb-4" onClick={() => setForm('new')}>
          <i className="fas fa-plus" aria-hidden="true" /> Dodaj turniej
        </button>
      )}
      {form !== null && (
        <PoolForm
          key={form === 'new' ? form : form.id}
          pool={form === 'new' ? undefined : form}
          onDone={() => setForm(null)}
        />
      )}
      {data.length === 0 && <div className="card card-body text-center text-muted">Brak turniejów</div>}
      <div className="grid gap-4 md:grid-cols-2">
        {data.map((pool) => (
          <PoolCard key={pool.id} pool={pool} onEdit={isAdmin ? () => setForm(pool) : undefined} />
        ))}
      </div>
    </>
  )
}

function HallOfFameRow({ entry, isMe }: { entry: HallOfFameEntry; isMe: boolean }) {
  return (
    <tr className={isMe ? 'bg-highlight/70' : undefined}>
      <td className="w-full max-w-0 truncate px-4 py-2 font-medium sm:px-5">
        <Link to={`/players/${entry.user.id}`} className="text-ink hover:text-brand">
          {entry.user.username}
        </Link>
      </td>
      <td className="px-2 py-2 text-center">{entry.wins || '–'}</td>
      <td className="px-2 py-2 text-center">{entry.podiums || '–'}</td>
      <td className="hidden px-2 py-2 text-center sm:table-cell">{entry.editions}</td>
      <td className="hidden px-2 py-2 text-center sm:table-cell">{entry.accuracy}</td>
      <td className="px-4 py-2 text-right font-bold sm:px-5">{pointsDisplay(entry.points)}</td>
    </tr>
  )
}

function HallOfFame() {
  const { user } = useAuth()
  const { data, isLoading, isError } = useHallOfFame()
  if (isLoading) return <Loading />
  if (isError || !data) return <ErrorBox />
  return (
    <div className="card overflow-x-auto">
      <table className="w-full text-sm tabular-nums">
        <thead>
          <tr className="border-b border-line text-xs text-muted">
            <th className="px-4 py-3 text-left font-semibold sm:px-5">Gracz</th>
            <th className="px-2 py-3 font-semibold">Wygrane</th>
            <th className="px-2 py-3 font-semibold">Podia</th>
            <th className="hidden px-2 py-3 font-semibold sm:table-cell">Edycje</th>
            <th className="hidden px-2 py-3 font-semibold sm:table-cell">Trafienia</th>
            <th className="px-4 py-3 text-right font-semibold sm:px-5">Punkty</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line/60">
          {data.map((entry) => (
            <HallOfFameRow key={entry.user.id} entry={entry} isMe={entry.user.id === user?.id} />
          ))}
        </tbody>
      </table>
    </div>
  )
}

// Every tournament with its podium, and the all-time table across them.
export default function TournamentsPage() {
  const [searchParams, setSearchParams] = useSearchParams()
  const allTime = searchParams.get('view') === 'all-time'
  useDocumentTitle('Turnieje')

  return (
    <>
      <h1 className="mb-4 flex items-center gap-2">
        <i className="fas fa-layer-group text-brand" aria-hidden="true" /> Turnieje
      </h1>
      <div className="mb-5 flex border-b border-line">
        <button
          type="button"
          onClick={() => setSearchParams({}, { replace: true })}
          className={`tab${allTime ? '' : ' tab-active'}`}
        >
          Edycje
        </button>
        <button
          type="button"
          onClick={() => setSearchParams({ view: 'all-time' }, { replace: true })}
          className={`tab${allTime ? ' tab-active' : ''}`}
        >
          Tabela wszech czasów
        </button>
      </div>
      {allTime ? <HallOfFame /> : <Editions />}
    </>
  )
}
