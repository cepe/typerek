import { useMemo } from 'react'
import { useMatch } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import type { Pool, PoolRef } from '@/api/types'

// The pages of a pool (a group of players competing in one tournament) live under
// /pools/:poolId. Elsewhere, links and requests are about the default pool.
export interface PoolScope {
  // In-app path of a page of the pool.
  path: (to: string) => string
  // API path of a resource of the pool.
  api: (path: string) => string
  // React Query key of a resource of the pool.
  key: (key: readonly unknown[]) => readonly unknown[]
}

export function poolScope(poolId: string | undefined): PoolScope {
  return {
    path: (to) => (poolId === undefined ? to : `/pools/${poolId}${to}`),
    api: (path) => (poolId === undefined ? path : `${path}?pool=${encodeURIComponent(poolId)}`),
    key: (key) => [...key, { pool: poolId }],
  }
}

// The pools the viewer takes part in, and those of other tournaments that they can still
// join. Another league of a tournament they already play in is none of their business.
export function poolsOfViewer(pools: Pool[]): Pool[] {
  const played = new Set(pools.filter(({ joined }) => joined).map(({ tournament }) => tournament))
  return pools.filter(({ joined, open, tournament }) => joined || (open && !played.has(tournament)))
}

// The newest pool of the viewer, or simply the newest one if they have none.
export function defaultPool(pools: Pool[]): Pool | undefined {
  return poolsOfViewer(pools)[0] ?? pools[0]
}

function useScopedPool(): { poolId: string | undefined; pool: Pool | undefined } {
  const chosenId = useMatch('/pools/:poolId/*')?.params.poolId
  const { data: pools = [] } = usePools()
  const pool = chosenId === undefined ? defaultPool(pools) : pools.find(({ id }) => String(id) === chosenId)
  return { poolId: chosenId ?? pool?.id.toString(), pool }
}

export function usePoolScope(): PoolScope {
  const { poolId } = useScopedPool()
  return useMemo(() => poolScope(poolId), [poolId])
}

// The pool in scope, once loaded.
export function useCurrentPool(): Pool | undefined {
  return useScopedPool().pool
}

// "Euro 2024", or "Euro 2024 · friends" when a tournament had more than one pool.
export function poolTitle({ tournament, name }: PoolRef): string {
  return name ? `${tournament} · ${name}` : tournament
}
