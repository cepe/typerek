import { useNavigate } from 'react-router-dom'
import { apiErrorMessage } from '@/api/client'
import { useAnswerInvitation } from '@/api/hooks'
import type { Pool } from '@/api/types'
import { poolTitle } from '@/lib/pool'

// Asks the viewer to answer an invitation to a pool.
export default function PoolInvitation({ pool }: { pool: Pool }) {
  const navigate = useNavigate()
  const answer = useAnswerInvitation(pool.id)
  const onDecline = () => {
    if (window.confirm(`Odrzucić zaproszenie do: ${poolTitle(pool)}?`)) answer.mutate(false)
  }
  return (
    <section className="card card-body mb-4 flex flex-wrap items-center justify-between gap-3">
      <p>
        <i className="far fa-envelope text-brand" aria-hidden="true" /> Zaproszenie do ligi:{' '}
        <span className="font-semibold text-ink">{poolTitle(pool)}</span>
        {answer.isError && (
          <span role="alert" className="block text-danger">{apiErrorMessage(answer.error)}</span>
        )}
      </p>
      <div className="flex gap-2">
        <button type="button" className="btn btn-ghost btn-sm" disabled={answer.isPending} onClick={onDecline}>
          Odrzuć
        </button>
        <button
          type="button"
          className="btn btn-brand btn-sm"
          disabled={answer.isPending}
          onClick={() => answer.mutate(true, { onSuccess: () => navigate(`/pools/${pool.id}/matches`) })}
        >
          Dołącz
        </button>
      </div>
    </section>
  )
}
