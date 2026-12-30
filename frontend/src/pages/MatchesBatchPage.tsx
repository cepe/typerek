import { useState } from 'react'
import { Navigate } from 'react-router-dom'
import MatchesEditor from '@/components/MatchesEditor'
import ScheduleImport from '@/components/ScheduleImport'
import { poolTitle, useCurrentPool, usePoolScope } from '@/lib/pool'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

const TABS = [['add', 'Dodaj'], ['edit', 'Edytuj']] as const

// Adding a whole schedule, and editing many matches at once.
export default function MatchesBatchPage() {
  const pool = useCurrentPool()
  const { path } = usePoolScope()
  const [tab, setTab] = useState<'add' | 'edit'>('add')

  useDocumentTitle('Wiele meczów')

  if (!pool?.can_manage_matches) return <Navigate to={path('/matches')} replace />

  return (
    <>
      <h1 className="flex items-center gap-2">
        <i className="fas fa-list text-brand" aria-hidden="true" /> Wiele meczów
      </h1>
      <p className="mb-4 mt-1 text-sm text-muted">
        {poolTitle(pool)}. Mecze są wspólne dla wszystkich lig tego turnieju.
      </p>
      <div className="mb-5 flex border-b border-line">
        {TABS.map(([key, label]) => (
          <button key={key} type="button" aria-pressed={tab === key} onClick={() => setTab(key)} className={`tab${tab === key ? ' tab-active' : ''}`}>
            {label}
          </button>
        ))}
      </div>
      {/* Hidden rather than left out, so that switching does not lose what was typed. */}
      <section className="card card-body" hidden={tab !== 'add'}>
        <ScheduleImport />
      </section>
      <div hidden={tab !== 'edit'}>
        <MatchesEditor />
      </div>
    </>
  )
}
