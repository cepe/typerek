import { useState } from 'react'
import { Link } from 'react-router-dom'
import { useDeletePool, usePools, useSetPlayer } from '@/api/hooks'
import type { Pool } from '@/api/types'
import { useAuth } from '@/auth/AuthContext'
import { apiErrorMessage } from '@/api/client'
import Alert from '@/components/Alert'
import PoolForm from '@/components/PoolForm'
import RankBadge from '@/components/RankBadge'
import { ErrorBox, Loading } from '@/components/Status'
import { pointsDisplay } from '@/lib/format'
import { poolTitle, useCurrentPool } from '@/lib/pool'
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

interface Actions {
  onEdit: (pool: Pool) => void
  onDelete: (pool: Pool) => void
}

// `actions` are for administrators.
function PoolCard({ pool, actions }: { pool: Pool; actions?: Actions }) {
  const current = useCurrentPool()?.id === pool.id
  return (
    <section className={`card overflow-hidden ${current ? 'ring-2 ring-brand' : ''}`} aria-current={current || undefined}>
      <div className="card-header flex-wrap gap-y-1">
        <Link to={`/pools/${pool.id}/ranking`} className="text-base font-bold text-ink hover:text-brand">
          {poolTitle(pool)}
        </Link>
        {current && <span className="badge badge-success mr-auto">Wybrany</span>}
        <span className="ml-auto flex items-center gap-2 whitespace-nowrap text-xs text-muted">
          {matchCountLabel(pool.matches)} · graczy: {pool.players}
          {pool.can_invite && pool.open && !pool.joined && <JoinButton pool={pool} />}
          {actions && (
            <button type="button" className="p-1 hover:text-brand" onClick={() => actions.onEdit(pool)} aria-label={`Edytuj ${poolTitle(pool)}`}>
              <i className="fas fa-pencil" aria-hidden="true" />
            </button>
          )}
          {actions && !pool.has_bets && (
            <button type="button" className="p-1 hover:text-danger" onClick={() => actions.onDelete(pool)} aria-label={`Usuń ${poolTitle(pool)}`}>
              <i className="fas fa-trash" aria-hidden="true" />
            </button>
          )}
        </span>
      </div>
      <Podium pool={pool} />
    </section>
  )
}

// Those who may add players to a pool may add themselves.
function JoinButton({ pool }: { pool: Pool }) {
  const { user } = useAuth()
  const setPlayer = useSetPlayer(pool.id)
  if (!user) return null
  return (
    <button type="button" className="btn btn-outline btn-sm" disabled={setPlayer.isPending} onClick={() => setPlayer.mutate({ id: user.id, plays: true })}>
      Dołącz
    </button>
  )
}

function PoolGrid({ pools, actions }: { pools: Pool[]; actions?: Actions }) {
  return (
    <div className="grid gap-4 md:grid-cols-2">
      {pools.map((pool) => (
        <PoolCard key={pool.id} pool={pool} actions={actions} />
      ))}
    </div>
  )
}

// The viewer's tournaments, newest first, then the others
// that they help to run. Administrators run all of them.
export default function TournamentsPage() {
  const { isAdmin } = useAuth()
  const { data, isLoading } = usePools()
  // The pool being edited, or 'new'.
  const [form, setForm] = useState<Pool | 'new' | null>(null)
  const deletePool = useDeletePool()
  useDocumentTitle('Turnieje')

  if (isLoading) return <Loading />
  if (!data) return <ErrorBox />
  const own = data.filter(({ joined }) => joined)
  // Leagues share their matches, so those who manage them need just one way in.
  const reachable = new Set(own.map(({ tournament }) => tournament))
  const others = data.filter(
    (pool) =>
      !own.includes(pool) &&
      (pool.can_invite || (pool.can_manage_matches && !reachable.has(pool.tournament))),
  )
  const onDelete = (pool: Pool) => {
    // The matches belong to the tournament, which may have other leagues.
    const last = data.every(({ id, tournament }) => id === pool.id || tournament !== pool.tournament)
    const what = last ? `mecze: ${pool.matches}, gracze: ${pool.players}` : `gracze: ${pool.players}`
    if (!window.confirm(`Usunąć ${poolTitle(pool)}? Zniknie razem z zawartością (${what}).`)) return
    setForm(null)
    deletePool.mutate(pool.id)
  }
  const actions = isAdmin ? { onEdit: setForm, onDelete } : undefined
  return (
    <>
      <h1 className="mb-4 flex items-center gap-2">
        <i className="fas fa-layer-group text-brand" aria-hidden="true" /> Turnieje
      </h1>
      {deletePool.isError && (
        <Alert kind="alert" onClose={() => deletePool.reset()}>
          {apiErrorMessage(deletePool.error)}
        </Alert>
      )}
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
      {own.length + others.length === 0 && <div className="card card-body text-center text-muted">{isAdmin ? 'Brak turniejów. Dodaj pierwszy.' : 'Nie należysz jeszcze do żadnej ligi. Zobaczysz ją, gdy ktoś Cię do niej doda.'}</div>}
      <PoolGrid pools={own} actions={actions} />
      {others.length > 0 && (
        <>
          <h2 className="mb-4 mt-8">Pozostałe turnieje</h2>
          <PoolGrid pools={others} actions={actions} />
        </>
      )}
    </>
  )
}
