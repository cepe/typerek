import { useState } from 'react'
import { Navigate } from 'react-router-dom'
import { useAuth } from '@/auth/AuthContext'
import {
  useAddPlayersOf,
  useChangeRoles,
  useCreateInvitation,
  usePools,
  useResendInvitation,
  useSetFin,
  useSetPlayer,
  useUsers,
  type Roles,
} from '@/api/hooks'
import type { Pool, User } from '@/api/types'
import AccountLink from '@/components/AccountLink'
import Alert from '@/components/Alert'
import InvitationLinks from '@/components/InvitationLinks'
import PoolLink from '@/components/PoolLink'
import StatusBadge from '@/components/StatusBadge'
import { ErrorBox, Loading } from '@/components/Status'
import { matchesName } from '@/lib/format'
import { poolTitle, useCurrentPool } from '@/lib/pool'
import { useAccountLink } from '@/lib/useAccountLink'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

// Whether the player has settled up.
function FinToggle({ user, onError }: { user: User; onError: (error: unknown) => void }) {
  const setFin = useSetFin()
  return (
    <button type="button" title="Kliknij, aby przełączyć" disabled={setFin.isPending} onClick={() => setFin.mutate({ id: user.id, fin: !user.fin }, { onError })}>
      {user.fin ? (
        <span className="badge badge-success cursor-pointer">Potwierdzony</span>
      ) : (
        <span className="badge badge-danger cursor-pointer">Niepotwierdzony</span>
      )}
    </button>
  )
}

const ROLES: { role: keyof Roles; label: string; title: string }[] = [
  { role: 'inviter', label: 'Zaprasza', title: 'Dodaje graczy do tej ligi i potwierdza ich udział' },
  { role: 'scorekeeper', label: 'Mecze i wyniki', title: 'Dodaje i zmienia mecze oraz wyniki całego turnieju' },
]

// Gives the user a role in the pool or takes it away. For admins.
function RoleToggles({ user, onError }: { user: User; onError: (error: unknown) => void }) {
  const change = useChangeRoles()
  return (
    <div className="mt-1 flex flex-wrap gap-1">
      {ROLES.map(({ role, label, title }) => (
        <button
          key={role}
          type="button"
          title={title}
          aria-pressed={user[role]}
          disabled={change.isPending}
          onClick={() => change.mutate({ id: user.id, roles: { [role]: !user[role] } }, { onError })}
          className={`badge cursor-pointer gap-1 ${user[role] ? 'badge-success' : 'border border-line text-muted'}`}
        >
          <i className={`fas ${user[role] ? 'fa-check' : 'fa-plus'}`} aria-hidden="true" /> {label}
        </button>
      ))}
    </div>
  )
}

// Adds everyone from another league, such as the previous edition.
function AddPlayersOf({ pools, onError, onClose }: { pools: Pool[]; onError: (error: unknown) => void; onClose: () => void }) {
  const add = useAddPlayersOf()
  const [from, setFrom] = useState(pools[0].id)
  const onClick = () => {
    const source = pools.find(({ id }) => id === from)
    if (!source || !window.confirm(`Dodać wszystkich graczy z: ${poolTitle(source)}?`)) return
    add.mutate(from, { onError })
  }
  return (
    <section className="card mb-4">
      <div className="card-body">
        <label className="label" htmlFor="players-from">Dodaj wszystkich graczy z turnieju</label>
        <div className="flex flex-wrap gap-3">
          <select id="players-from" className="field min-w-0 flex-1 basis-60" value={from} onChange={(e) => setFrom(Number(e.target.value))}>
            {pools.map((pool) => (
              <option key={pool.id} value={pool.id}>{poolTitle(pool)} (gracze: {pool.players})</option>
            ))}
          </select>
          <button type="button" className="btn btn-outline" disabled={add.isPending} onClick={onClick}>
            Dodaj wszystkich
          </button>
          <button type="button" className="btn-action" onClick={onClose}>Zamknij</button>
        </div>
        {add.isSuccess && <p role="status" className="mt-2 text-sm text-muted">Dodani gracze: {add.data.added}</p>}
      </div>
    </section>
  )
}

// Who plays in the league on the page, for admins and those who may add players to it.
export default function PlayersPage() {
  const { isAdmin } = useAuth()
  const { data: pools } = usePools()
  const { data: users, isLoading, isError } = useUsers()
  const pool = useCurrentPool()
  const createInvitation = useCreateInvitation()
  const resend = useResendInvitation()
  const setPlayer = useSetPlayer(pool?.id ?? 0)
  const { created, error, showLink, showError, clearError } = useAccountLink()
  const [login, setLogin] = useState('')
  const [addingMany, setAddingMany] = useState(false)

  useDocumentTitle('Gracze')

  if (!pool?.can_invite) return <Navigate to="/" replace />
  if (isLoading) return <Loading />
  if (isError || !users) return <ErrorBox />

  const players = users.filter((user) => user.fin !== null)
  const settled = players.filter((user) => user.fin).length
  const others = users.filter((user) => user.fin === null)
  // Someone can help to run a league without playing in it.
  const helpers = others.filter((user) => user.inviter || user.scorekeeper)
  const typed = login.trim()
  const found = typed ? others.filter((user) => matchesName(user.username, typed)) : []
  const taken = users.some((user) => user.username === typed)
  const sources = pools?.filter((other) => other.id !== pool.id && other.players > 0) ?? []
  // The link sets a password, so only administrators get those of administrators.
  const mayLetIn = (user: User) => !user.active && (isAdmin || !user.admin)
  const withoutPassword = players.filter(mayLetIn)

  const onCreate = async () => {
    if (await showLink(createInvitation.mutateAsync({ username: typed, poolId: pool.id }))) setLogin('')
  }
  const onAdd = (user: User) => {
    clearError()
    setPlayer.mutate({ id: user.id, plays: true }, { onError: showError, onSuccess: () => setLogin('') })
  }
  const onRemove = (user: User) => {
    const paid = user.fin ? ' Udział tej osoby jest już potwierdzony.' : ''
    if (!window.confirm(`Usunąć ${user.username} z: ${poolTitle(pool)}?${paid} Konto zostanie.`)) return
    clearError()
    setPlayer.mutate({ id: user.id, plays: false }, { onError: showError })
  }

  const row = (user: User) => (
    <div key={user.id} className="user-row">
      <div className="ur-user">
        <PoolLink to={`/users/${user.id}`} className="block truncate font-semibold text-ink hover:text-brand">
          {user.username}
        </PoolLink>
        {isAdmin && user.active && !user.admin && <RoleToggles user={user} onError={showError} />}
      </div>
      <div className="ur-status">
        <StatusBadge user={user} />
      </div>
      <div className="ur-pay">{user.fin !== null && <FinToggle user={user} onError={showError} />}</div>
      <div className="ur-actions">
        {user.fin !== null && mayLetIn(user) && (
          <button type="button" className="btn-action" onClick={() => showLink(resend.mutateAsync(user.id))}>
            <i className="fas fa-link" aria-hidden="true" /> Link
          </button>
        )}
        {pool.open && user.fin === null && (
          <button type="button" className="btn-action" disabled={setPlayer.isPending} onClick={() => onAdd(user)}>
            <i className="fas fa-plus" aria-hidden="true" /> Dodaj
          </button>
        )}
        {pool.open && user.fin !== null && !user.has_bets && (
          <button type="button" className="btn-action btn-action-danger" disabled={setPlayer.isPending} onClick={() => onRemove(user)}>
            <i className="fas fa-user-minus" aria-hidden="true" /> Usuń
          </button>
        )}
      </div>
    </div>
  )

  return (
    <>
      <div className="mb-1 flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <h1 className="flex items-center gap-2">
          <i className="fas fa-user-check text-brand" aria-hidden="true" /> Gracze{' '}
          <span className="badge-count">{players.length}</span>
        </h1>
        {pool.open && sources.length > 0 && !addingMany && (
          <button type="button" className="btn-action" onClick={() => setAddingMany(true)}>
            <i className="fas fa-users" aria-hidden="true" /> Dodaj graczy z innego turnieju
          </button>
        )}
      </div>
      <p className="mb-4 text-sm text-muted">
        Potwierdzeni: {settled} z {players.length}.{' '}
        {pool.open
          ? 'Usunąć można tylko kogoś, kto jeszcze nie typował.'
          : 'Ten turniej już się skończył, więc lista graczy się nie zmieni.'}
      </p>
      {error && (
        <Alert kind="alert" onClose={clearError}>
          {error}
        </Alert>
      )}
      {created && <AccountLink created={created} />}
      {/* One way of adding at a time: a login here has nothing to do with the other tournament there. */}
      {pool.open && addingMany && sources.length > 0 && (
        <AddPlayersOf key={pool.id} pools={sources} onError={showError} onClose={() => setAddingMany(false)} />
      )}
      {pool.open && !(addingMany && sources.length > 0) && (
        <section className="card mb-4 overflow-hidden">
          <div className="card-body">
            <label className="label" htmlFor="add-player">Dodaj gracza</label>
            <input
              id="add-player"
              type="search"
              className="field"
              placeholder="Wpisz login"
              autoCapitalize="none"
              autoComplete="off"
              value={login}
              onChange={(event) => setLogin(event.target.value)}
            />
          </div>
          {typed && (
            <div className="max-h-80 divide-y divide-line/60 overflow-y-auto border-t border-line">
              {found.map(row)}
              {taken ? (
                found.length === 0 && <p className="px-4 py-3 text-sm text-muted">{typed} już tu gra.</p>
              ) : (
                <div className="flex items-center justify-between gap-3 px-4 py-3 text-sm">
                  <span className="min-w-0 truncate text-muted">
                    Nowa osoba: <span className="font-semibold text-ink">{typed}</span>
                  </span>
                  <button type="button" className="btn btn-outline btn-sm shrink-0" disabled={createInvitation.isPending} onClick={onCreate}>
                    Załóż konto i dodaj
                  </button>
                </div>
              )}
            </div>
          )}
        </section>
      )}
      {pool.open && withoutPassword.length > 0 && (
        <InvitationLinks users={withoutPassword} onError={(err) => (err ? showError(err) : clearError())} />
      )}

      <section className="card mb-8 overflow-hidden">
        <div className="user-head">
          <span>Gracz</span>
          <span>Stan konta</span>
          <span>Udział</span>
          <span className="justify-self-end">Akcje</span>
        </div>
        {players.length === 0 && <p className="card-body text-center text-muted">Nikt jeszcze nie gra.</p>}
        <div className="divide-y divide-line/60">{players.map(row)}</div>
      </section>

      {helpers.length > 0 && (
        <>
          <h2 className="mb-4">Pomagają, ale nie grają</h2>
          <section className="card divide-y divide-line/60 overflow-hidden">{helpers.map(row)}</section>
        </>
      )}
    </>
  )
}
