import { useEffect, useRef, useState } from 'react'
import type { InvitationCreated } from '@/api/types'

// The link with which someone sets their password. It shows up at the top of a page with a long
// list, so it scrolls into view.
export default function AccountLink({ created }: { created: InvitationCreated }) {
  const card = useRef<HTMLElement>(null)
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    setCopied(false)
    card.current?.scrollIntoView({ behavior: 'smooth', block: 'center' })
  }, [created])

  const copyLink = async () => {
    await navigator.clipboard.writeText(created.url)
    setCopied(true)
  }

  return (
    <section ref={card} className="card card-body mb-8">
      <p className="mb-2 text-muted">
        {created.user.active ? 'Zmiana hasła' : 'Zaproszenie do Typerka'} · {created.user.username}. Link działa 72 godziny:
      </p>
      <div className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className="flex items-center justify-between gap-3 border-b border-line px-3 py-2">
          <span className="text-xs font-semibold text-muted">Link aktywacyjny</span>
          <button type="button" className="btn btn-sm btn-outline" onClick={copyLink}>
            <i className="fas fa-copy" aria-hidden="true" /> {copied ? 'Skopiowano!' : 'Kopiuj'}
          </button>
        </div>
        <pre className="whitespace-pre-wrap break-all p-3 text-sm text-ink">{created.url}</pre>
      </div>
    </section>
  )
}
