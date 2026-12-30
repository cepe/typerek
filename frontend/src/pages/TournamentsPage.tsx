import { useState } from 'react'
import { Link } from 'react-router-dom'
import { useAnswerInvitation, usePools } from '@/api/hooks'
import type { Pool } from '@/api/types'
import { useAuth } from '@/auth/AuthContext'
import PoolForm from '@/components/PoolForm'
import RankBadge from '@/components/RankBadge'
import { ErrorBox, Loading } from '@/components/Status'
import { pointsDisplay } from '@/lib/format'
import { poolsOfViewer, poolTitle } from '@/lib/pool'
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
          {pool.can_invite && pool.open && !pool.joined && !pool.invited && <JoinButton pool={pool} />}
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

// Those who may invite people to a pool need no invitation themselves.
function JoinButton({ pool }: { pool: Pool }) {
  const answer = useAnswerInvitation(pool.id)
  return (
    <button type="button" className="btn btn-outline btn-sm" disabled={answer.isPending} onClick={() => answer.mutate(true)}>
      Dołącz
    </button>
  )
}

function PoolGrid({ pools, onEdit }: { pools: Pool[]; onEdit?: (pool: Pool) => void }) {
  return (
    <div className="grid gap-4 md:grid-cols-2">
      {pools.map((pool) => (
        <PoolCard key={pool.id} pool={pool} onEdit={onEdit && (() => onEdit(pool))} />
      ))}
    </div>
  )
}

// The viewer's tournaments and those they are invited to, newest first, then the others
// that they help to run. Administrators run all of them.
export default function TournamentsPage() {
  const { isAdmin } = useAuth()
  const { data, isLoading } = usePools()
  // The pool being edited, or 'new'.
  const [form, setForm] = useState<Pool | 'new' | null>(null)
  useDocumentTitle('Turnieje')

  if (isLoading) return <Loading />
  if (!data) return <ErrorBox />
  const own = poolsOfViewer(data)
  // Leagues share their matches, so those who manage them need just one way in.
  const reachable = new Set(own.map(({ tournament }) => tournament))
  const others = data.filter(
    (pool) =>
      !own.includes(pool) &&
      (pool.can_invite || (pool.can_manage_matches && !reachable.has(pool.tournament))),
  )
  const onEdit = isAdmin ? setForm : undefined
  return (
    <>
      <h1 className="mb-4 flex items-center gap-2">
        <i className="fas fa-layer-group text-brand" aria-hidden="true" /> Turnieje
      </h1>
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
      {own.length + others.length === 0 && <div className="card card-body text-center text-muted">{isAdmin ? 'Brak turniejów. Dodaj pierwszy.' : 'Nie należysz jeszcze do żadnej ligi. Dołączysz do niej, gdy dostaniesz zaproszenie.'}</div>}
      <PoolGrid pools={own} onEdit={onEdit} />
      {others.length > 0 && (
        <>
          <h2 className="mb-4 mt-8">Pozostałe turnieje</h2>
          <PoolGrid pools={others} onEdit={onEdit} />
        </>
      )}
    </>
  )
}
