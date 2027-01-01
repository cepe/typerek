import { useState, type FormEvent } from 'react'
import { Link, Navigate } from 'react-router-dom'
import { useAuth } from '@/auth/AuthContext'
import { useCreateInvitation, useDeleteUser, usePools, useResendInvitation, useUsers } from '@/api/hooks'
import type { User } from '@/api/types'
import AccountLink from '@/components/AccountLink'
import Alert from '@/components/Alert'
import StatusBadge from '@/components/StatusBadge'
import { ErrorBox, Loading } from '@/components/Status'
import { matchesName } from '@/lib/format'
import { poolTitle } from '@/lib/pool'
import { useAccountLink } from '@/lib/useAccountLink'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

// Those who only help to run a league have the players of it instead of all accounts.
export default function UsersPage() {
  const { isAdmin } = useAuth()
  const { data: pools, isLoading } = usePools()
  if (isAdmin) return <Accounts />
  if (isLoading) return <Loading />
  const own = pools?.find((pool) => pool.can_invite)
  return <Navigate to={own ? `/pools/${own.id}/users` : '/'} replace />
}

// All accounts, whatever tournaments they play in. Works without any tournament too, so that
// people can be invited first.
function Accounts() {
  const { user: me } = useAuth()
  const { data: pools } = usePools()
  const { data: users, isLoading, isError } = useUsers()
  const createInvitation = useCreateInvitation()
  const resend = useResendInvitation()
  const deleteUser = useDeleteUser()
  const { created, error, showLink, showError, clearError } = useAccountLink()
  const [username, setUsername] = useState('')
  const [poolId, setPoolId] = useState('')
  const [search, setSearch] = useState('')

  useDocumentTitle('Użytkownicy')

  const open = pools?.filter((pool) => pool.open) ?? []
  const found = users?.filter((user) => matchesName(user.username, search)) ?? []

  const onCreate = async (event: FormEvent) => {
    event.preventDefault()
    const request = createInvitation.mutateAsync({ username, poolId: poolId ? Number(poolId) : undefined })
    if (await showLink(request)) setUsername('')
  }
  const onLink = (user: User) => {
    if (user.active && !window.confirm(`Wygenerować link do zmiany hasła dla ${user.username}?`)) return
    void showLink(resend.mutateAsync(user.id))
  }
  const onDelete = (user: User) => {
    if (!window.confirm(`Usunąć konto ${user.username} ze wszystkich turniejów?`)) return
    clearError()
    deleteUser.mutate(user.id, { onError: showError })
  }

  return (
    <>
      <h1 className="mb-1 flex items-center gap-2">
        <i className="fas fa-users text-brand" aria-hidden="true" /> Użytkownicy{' '}
        <span className="badge-count">{users?.length ?? 0}</span>
      </h1>
      <p className="mb-4 text-sm text-muted">
        Wszystkie konta w Typerku. Kto gra w danym turnieju, ustawisz na stronie „Gracze”.
      </p>
      {error && (
        <Alert kind="alert" onClose={clearError}>
          {error}
        </Alert>
      )}

      <form onSubmit={onCreate} className="card card-body mb-8 flex flex-col gap-3 sm:flex-row sm:items-end">
        <div className="flex-1">
          <label className="label" htmlFor="invite-username">Login nowej osoby</label>
          <input
            id="invite-username"
            className="field"
            autoCapitalize="none"
            value={username}
            onChange={(event) => setUsername(event.target.value)}
          />
        </div>
        {open.length > 0 && (
          <div className="flex-1">
            <label className="label" htmlFor="invite-pool">Dodaj od razu do</label>
            <select id="invite-pool" className="field" value={poolId} onChange={(event) => setPoolId(event.target.value)}>
              <option value="">żadnego turnieju</option>
              {open.map((pool) => (
                <option key={pool.id} value={pool.id}>{poolTitle(pool)}</option>
              ))}
            </select>
          </div>
        )}
        <button type="submit" className="btn btn-brand" disabled={createInvitation.isPending}>
          Zaproś do Typerka
        </button>
      </form>

      {created && <AccountLink created={created} />}

      {isLoading ? (
        <Loading />
      ) : isError || !users ? (
        <ErrorBox />
      ) : (
        <section className="card overflow-hidden">
          <div className="card-header">
            <h3 className="text-sm">Konta</h3>
            <input
              type="search"
              aria-label="Szukaj"
              placeholder="Szukaj"
              className="field w-40 sm:w-56"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
          </div>
          <div className="divide-y divide-line/60">
            {found.map((user) => (
              <div key={user.id} className="account-row">
                <div className="ur-user">
                  <Link
                    to={`/players/${user.id}`}
                    title={user.admin ? 'Admin' : undefined}
                    className={`block truncate font-semibold hover:text-brand ${user.admin ? 'text-danger' : 'text-ink'}`}
                  >
                    {user.username}
                  </Link>
                  {user.invited_by && <div className="truncate text-xs text-muted">zaproszony przez {user.invited_by}</div>}
                </div>
                <div className="ur-status">
                  <StatusBadge user={user} />
                </div>
                {me?.id !== user.id && (
                  <div className="ur-actions">
                    <button type="button" className="btn-action" onClick={() => onLink(user)}>
                      <i className={`fas ${user.active ? 'fa-key' : 'fa-link'}`} aria-hidden="true" /> {user.active ? 'Hasło' : 'Link'}
                    </button>
                    <button type="button" className="btn-action btn-action-danger" onClick={() => onDelete(user)}>
                      <i className="fas fa-trash" aria-hidden="true" /> Usuń
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      )}
    </>
  )
}
