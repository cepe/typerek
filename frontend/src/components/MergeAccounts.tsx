import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { apiErrorMessage } from '@/api/client'
import { useLatestMerge, useMergeAccounts, useMergePlan, useUndoMerge, useUsers } from '@/api/hooks'
import type { MergePlan, MergeSide } from '@/api/types'
import { useAuth } from '@/auth/AuthContext'
import Alert from '@/components/Alert'
import { poolTitle } from '@/lib/pool'

type Account = { id: number; username: string }

function Side({ title, side }: { title: string; side: MergeSide }) {
  return (
    <div className="rounded-lg border border-line p-3">
      <p className="text-xs font-semibold text-muted">{title}</p>
      <p className="font-semibold text-ink">
        {side.username} <span className="text-xs font-normal text-muted">{side.active ? 'ma hasło' : 'bez hasła'}</span>
      </p>
      <ul className="mt-1 text-sm text-muted">
        {side.seasons.map(({ pool, username, has_bets }) => (
          <li key={pool.id}>
            {poolTitle(pool)}
            {username !== side.username && ` · jako ${username}`}
            {!has_bets && ' · bez typów'}
          </li>
        ))}
        {side.seasons.length === 0 && <li>Brak edycji</li>}
      </ul>
    </div>
  )
}

// What the merge changes for the person who signs in.
function Consequences({ plan: { kept, removed, username } }: { plan: MergePlan }) {
  const shared = kept.seasons.filter(({ pool }) => removed.seasons.some((other) => other.pool.id === pool.id))
  return (
    <ul className="list-disc space-y-1 pl-5 text-sm">
      <li>
        Login po połączeniu: <strong>{username}</strong>
        {username !== kept.username && ` (zamiast ${kept.username}, więc daj znać tej osobie)`}
      </li>
      <li>Wyniki i nicki w dawnych rankingach się nie zmienią.</li>
      <li>
        {removed.active ? 'Hasło' : 'Link wysłany wcześniej do'} konta {removed.username} przestanie działać.{' '}
        {kept.active
          ? `Zostaje hasło konta ${kept.username}.`
          : 'Połączone konto nie ma hasła, więc trzeba będzie wysłać link.'}
      </li>
      {shared.map(({ pool }) => (
        <li key={pool.id}>{poolTitle(pool)}: zniknie udział bez typów, bo oba konta są w tej lidze.</li>
      ))}
    </ul>
  )
}

function MergeForm({ user, onClose }: { user: Account; onClose: () => void }) {
  const navigate = useNavigate()
  const { refresh } = useAuth()
  const { data: users } = useUsers()
  const merge = useMergeAccounts()
  const [other, setOther] = useState<number | null>(null)
  const [swapped, setSwapped] = useState(false)
  // The first of the two is the one to keep.
  const [first, second] = swapped && other !== null ? [other, user.id] : [user.id, other]
  const { data: plan, error, isFetching } = useMergePlan(first, second)

  const onMerge = (kept: MergeSide, removed: MergeSide) =>
    merge.mutate(
      { kept: kept.id, removed: removed.id },
      {
        onSuccess: () => {
          // Even when it is about others: the viewer's favorites may have changed.
          void refresh()
          onClose()
          navigate(`/players/${kept.id}`, { replace: true })
        },
      },
    )

  const problem = merge.error ?? error
  return (
    <section className="card card-body mt-5 space-y-4">
      <h2 className="text-lg">Połącz z innym kontem</h2>
      {problem && <Alert kind="alert">{apiErrorMessage(problem)}</Alert>}
      <div>
        <label className="label" htmlFor="merge-with">Drugie konto tej samej osoby</label>
        <select
          id="merge-with"
          className="field"
          value={other ?? ''}
          onChange={(e) => {
            setOther(e.target.value ? Number(e.target.value) : null)
            setSwapped(false)
            merge.reset()
          }}
        >
          <option value="">Wybierz…</option>
          {users?.filter(({ id }) => id !== user.id).map(({ id, username }) => (
            <option key={id} value={id}>{username}</option>
          ))}
        </select>
      </div>
      {plan && !error && (
        <>
          <div className="grid gap-3 sm:grid-cols-2">
            <Side title="Zostaje" side={plan.kept} />
            <Side title="Znika" side={plan.removed} />
          </div>
          {plan.can_swap && (
            <button type="button" className="btn btn-outline btn-sm" onClick={() => { setSwapped(!swapped); merge.reset() }}>
              Zostaw drugie konto
            </button>
          )}
          <Consequences plan={plan} />
        </>
      )}
      <div className="flex justify-end gap-2">
        <button type="button" className="btn btn-ghost" onClick={onClose}>Anuluj</button>
        <button
          type="button"
          className="btn btn-brand"
          disabled={!plan || !!error || isFetching || merge.isPending}
          onClick={() => plan && onMerge(plan.kept, plan.removed)}
        >
          {merge.isPending ? 'Łączę…' : 'Połącz konta'}
        </button>
      </div>
    </section>
  )
}

// Merges the account with another one of the same person, or undoes that. Admins only.
export default function MergeAccounts({ user }: { user: Account }) {
  const { user: me, refresh } = useAuth()
  const { data: latest } = useLatestMerge(user.id)
  const undo = useUndoMerge(user.id)
  const [open, setOpen] = useState(false)

  const onUndo = () => {
    if (!latest) return
    const renamed = latest.kept_username !== user.username
    const question =
      `Rozłączyć konta ${latest.kept_username} i ${latest.removed_username}? To drugie wróci bez hasła, ról i ustawień.` +
      (renamed ? ` Login tego konta zmieni się z ${user.username} na ${latest.kept_username}, więc daj znać tej osobie.` : '')
    if (!window.confirm(question)) return
    undo.mutate(latest.id, { onSuccess: () => void (me?.id === user.id && refresh()) })
  }

  if (open) return <MergeForm user={user} onClose={() => setOpen(false)} />
  return (
    <div className="mt-5 space-y-3">
      {undo.isError && (
        <Alert kind="alert" onClose={() => undo.reset()}>
          {apiErrorMessage(undo.error)}
        </Alert>
      )}
      {undo.isSuccess && (
        <Alert kind="notice" onClose={() => undo.reset()}>
          {undo.data.username} jest znów osobnym kontem. Link do ustawienia hasła wygenerujesz w zakładce Zaproszenia. Jeśli miało role, nadaj je ponownie, gdy będzie miało hasło.
        </Alert>
      )}
      <div className="flex flex-wrap items-center gap-3">
        <button type="button" className="btn btn-outline btn-sm" onClick={() => { undo.reset(); setOpen(true) }}>
          <i className="fas fa-link" aria-hidden="true" /> Połącz z innym kontem
        </button>
        {latest && (
          <button type="button" className="btn btn-ghost btn-sm" disabled={undo.isPending} onClick={onUndo}>
            Cofnij połączenie: {latest.kept_username} + {latest.removed_username}
          </button>
        )}
      </div>
    </div>
  )
}
