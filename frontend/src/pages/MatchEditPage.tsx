import { Navigate, useNavigate, useParams } from 'react-router-dom'
import { apiErrorMessage } from '@/api/client'
import { useDeleteMatch, useMatch, useUpdateMatch } from '@/api/hooks'
import type { MatchDetail } from '@/api/types'
import { useAuth } from '@/auth/AuthContext'
import Alert from '@/components/Alert'
import MatchForm from '@/components/MatchForm'
import { ErrorBox, Loading } from '@/components/Status'
import { usePoolScope } from '@/lib/pool'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

// Deletes the match together with the bets on it. Once it has started, the server only
// allows that if there are none.
function DeleteMatch({ match }: { match: MatchDetail }) {
  const navigate = useNavigate()
  const { path } = usePoolScope()
  const remove = useDeleteMatch()
  const onDelete = () => {
    if (!window.confirm(`Usunąć mecz ${match.team_a} – ${match.team_b} razem z typami?`)) return
    remove.mutate(match.id, { onSuccess: () => navigate(path('/matches'), { replace: true }) })
  }
  return (
    <div className="mt-6 max-w-3xl">
      {remove.isError && (
        <Alert kind="alert" onClose={() => remove.reset()}>
          {apiErrorMessage(remove.error)}
        </Alert>
      )}
      <button type="button" className="btn btn-ghost" onClick={onDelete} disabled={remove.isPending}>
        <i className="fas fa-trash" aria-hidden="true" /> Usuń mecz
      </button>
    </div>
  )
}

export default function MatchEditPage() {
  const { id = '' } = useParams()
  const { isAdmin } = useAuth()
  const { path } = usePoolScope()
  const { data: match, isLoading } = useMatch(id)
  const update = useUpdateMatch(Number(id))

  useDocumentTitle('Edycja meczu')

  if (!isAdmin) return <Navigate to={path(`/matches/${id}`)} replace />
  if (isLoading) return <Loading />
  if (!match) return <ErrorBox />

  return (
    <>
      <h1 className="mb-4 flex items-center gap-2">
        <i className="fas fa-pencil text-brand" aria-hidden="true" /> Edycja meczu
      </h1>
      <section className="card card-body max-w-3xl">
        <MatchForm match={match} onSave={update.mutateAsync} />
      </section>
      <DeleteMatch match={match} />
    </>
  )
}
