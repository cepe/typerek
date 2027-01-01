import { useMatch, useNavigate } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import type { Pool } from '@/api/types'
import { poolTitle, rememberPool, useCurrentPool } from '@/lib/pool'

// The page to show in the other pool: the same kind of page, as far as there is one for the viewer.
export function pageIn(pool: Pool, section: string | undefined, onPlayersPage: boolean): string {
  let page = section === 'ranking' || section === 'users' ? 'ranking' : 'matches'
  if (onPlayersPage && pool.can_invite) page = 'users'
  return `/pools/${pool.id}/${page}`
}

// Says which tournament all the pages are about, and switches to another one.
export default function PoolSwitcher() {
  const navigate = useNavigate()
  const { data: pools = [] } = usePools()
  const pool = useCurrentPool()
  const section = useMatch('/pools/:poolId/:section/*')?.params.section
  const onPlayersPage = useMatch('/pools/:poolId/users') !== null
  if (!pool) return null

  const onChange = (id: string) => {
    const next = pools.find((other) => String(other.id) === id)
    if (!next) return
    rememberPool(pools, next.id, true)
    navigate(pageIn(next, section, onPlayersPage))
  }

  if (pools.length === 1) {
    return <span className="min-w-0 flex-1 truncate font-bold lg:max-w-56" title={poolTitle(pool)}>{poolTitle(pool)}</span>
  }
  return (
    <div className="relative min-w-0 flex-1 lg:w-60 lg:flex-initial">
      <select
        aria-label="Turniej"
        title={poolTitle(pool)}
        className="w-full cursor-pointer appearance-none truncate rounded-lg bg-raised py-2 pl-3 pr-8 text-sm font-bold text-ink shadow-sm focus:outline-none focus:ring-2 focus:ring-white/70"
        value={pool.id}
        onChange={(event) => onChange(event.target.value)}
      >
        {pools.map((other) => (
          <option key={other.id} value={other.id}>{poolTitle(other)}</option>
        ))}
      </select>
      <i className="fas fa-chevron-down pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-xs text-brand" aria-hidden="true" />
    </div>
  )
}
