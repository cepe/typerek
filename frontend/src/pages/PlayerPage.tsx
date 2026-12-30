import { Link, useParams } from 'react-router-dom'
import { useCareer } from '@/api/hooks'
import { useAuth } from '@/auth/AuthContext'
import MergeAccounts from '@/components/MergeAccounts'
import RankBadge from '@/components/RankBadge'
import { ErrorBox, Loading } from '@/components/Status'
import { pointsDisplay } from '@/lib/format'
import { poolTitle } from '@/lib/pool'
import { useDocumentTitle } from '@/lib/useDocumentTitle'

// A player's results in every edition they took part in, latest first.
export default function PlayerPage() {
  const { id = '' } = useParams()
  const { isAdmin } = useAuth()
  const { data, isLoading } = useCareer(id)
  const username = data?.user.username
  useDocumentTitle(username ? `Historia: ${username}` : undefined)

  if (isLoading) return <Loading />
  if (!data) return <ErrorBox />

  return (
    <>
      <h1 className="mb-5 flex items-center gap-2">
        <i className="fas fa-user text-brand" aria-hidden="true" /> {username}
      </h1>
      {data.seasons.length === 0 && (
        <div className="card card-body text-center text-muted">Brak wyników do pokazania.</div>
      )}
      <ol className="card divide-y divide-line/60 overflow-hidden">
        {data.seasons.map((season) => (
          <li key={season.pool.id}>
            <Link
              to={`/pools/${season.pool.id}/users/${id}`}
              className="group flex items-center gap-3 px-4 py-3 sm:px-5"
            >
              <RankBadge position={season.position} />
              <span className="flex-1 leading-tight">
                <span className="block font-semibold text-ink group-hover:text-brand">{poolTitle(season.pool)}</span>
                <span className="text-xs text-muted">
                  {season.position}. z {season.players}
                  {season.username !== username && ` · jako ${season.username}`}
                </span>
              </span>
              <span className="text-right leading-tight">
                <span className="block font-bold tabular-nums text-ink">
                  {pointsDisplay(season.points)} <span className="text-xs font-normal text-muted">pkt</span>
                </span>
                <span className="text-xs tabular-nums text-muted">trafienia: {season.accuracy}</span>
              </span>
            </Link>
          </li>
        ))}
      </ol>
      {isAdmin && <MergeAccounts key={data.user.id} user={data.user} />}
    </>
  )
}
