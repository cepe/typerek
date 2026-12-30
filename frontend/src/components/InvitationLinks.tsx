import { useState } from 'react'
import { useInvitationLinks } from '@/api/hooks'
import type { InvitationLink, User } from '@/api/types'

const ALL = 'all'

// Links for all those invited to the pool in scope who cannot sign in yet. Each one sets the
// password of one person, so they are meant to be sent one by one. `users` are those who need
// one now, and `onError` gets null when a new attempt starts.
export default function InvitationLinks({ users, onError }: { users: User[]; onError: (error: unknown) => void }) {
  const links = useInvitationLinks()
  // What has been copied so far, to keep track of whom the link was sent to.
  const [copied, setCopied] = useState<ReadonlySet<number | typeof ALL>>(new Set())

  // Leaves out those who have set a password or whose invitation was taken back since.
  const shown = links.data?.filter(({ user }) => users.some(({ id }) => id === user.id)) ?? []
  const missing = links.isSuccess ? users.length - shown.length : 0

  const onGenerate = () => {
    onError(null)
    setCopied(new Set())
    links.mutate(undefined, { onError })
  }
  const copy = async (key: number | typeof ALL, text: string) => {
    onError(null)
    try {
      await navigator.clipboard.writeText(text)
      setCopied((previous) => new Set(previous).add(key))
    } catch (error) {
      onError(error)
    }
  }
  const asText = (list: InvitationLink[]) => list.map(({ user, url }) => `${user.username}: ${url}`).join('\n')

  return (
    <section className="card card-body mb-8">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-sm text-muted">Zaproszeni do ligi, którzy nie mają jeszcze hasła: {users.length}</p>
        <button type="button" className="btn btn-outline btn-sm" disabled={links.isPending} onClick={onGenerate}>
          <i className="fas fa-link" aria-hidden="true" /> Pokaż wszystkie linki
        </button>
      </div>
      {missing > 0 && (
        <p role="status" className="mt-3 text-sm text-danger">
          Na liście brakuje linków (osób: {missing}). Kliknij „Pokaż wszystkie linki” jeszcze raz.
        </p>
      )}
      {shown.length > 0 && (
        <>
          <p className="mt-3 text-sm text-muted">
            Każdy link ustawia hasło jednej osoby, więc wyślij go tylko jej, nie na wspólny czat. Linki działają 72
            godziny.
          </p>
          <ul className="mt-3 max-h-96 divide-y divide-line/60 overflow-y-auto rounded-lg border border-line">
            {shown.map(({ user, url }) => (
              <li key={user.id} className="flex items-center gap-3 px-3 py-2">
                <span className="w-32 shrink-0 truncate font-semibold text-ink">{user.username}</span>
                <span className="min-w-0 flex-1 truncate text-xs text-muted">{url}</span>
                <button
                  type="button"
                  className="btn-action shrink-0"
                  aria-label={`Kopiuj link: ${user.username}`}
                  onClick={() => copy(user.id, url)}
                >
                  <i className={`fas ${copied.has(user.id) ? 'fa-check text-brand' : 'fa-copy'}`} aria-hidden="true" />{' '}
                  {copied.has(user.id) ? 'Skopiowano' : 'Kopiuj'}
                </button>
              </li>
            ))}
          </ul>
          <button
            type="button"
            className="btn btn-outline btn-sm mt-3 self-start"
            onClick={() => copy(ALL, asText(shown))}
          >
            <i className="fas fa-copy" aria-hidden="true" /> {copied.has(ALL) ? 'Skopiowano listę' : 'Kopiuj całą listę'}
          </button>
        </>
      )}
    </section>
  )
}
