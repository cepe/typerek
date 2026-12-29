import { Navigate } from 'react-router-dom'
import { useCreateMatch } from '@/api/hooks'
import { useAuth } from '@/auth/AuthContext'
import MatchForm from '@/components/MatchForm'
import { usePoolScope } from '@/lib/pool'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

export default function MatchNewPage() {
  const { isAdmin } = useAuth()
  const { path } = usePoolScope()
  const create = useCreateMatch()

  useDocumentTitle('Nowy mecz')

  if (!isAdmin) return <Navigate to={path('/matches')} replace />

  return (
    <>
      <h1 className="mb-4 flex items-center gap-2">
        <i className="fas fa-plus text-brand" aria-hidden="true" /> Nowy mecz
      </h1>
      <section className="card card-body max-w-3xl">
        <MatchForm onSave={create.mutateAsync} />
      </section>
    </>
  )
}
