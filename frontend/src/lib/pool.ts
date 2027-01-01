import { useMemo } from 'react'
import { useMatch } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import type { Pool, PoolRef } from '@/api/types'

// The pages of a pool (a group of players competing in one tournament) live under
// /pools/:poolId. Elsewhere, links and requests are about the one opened last.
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

// The newest pool the viewer plays in, or simply the newest one if there is none. The API
// returns also those that they help to run; administrators get all.
export function defaultPool(pools: Pool[]): Pool | undefined {
  return pools.find(({ joined }) => joined) ?? pools[0]
}

// What was opened last, as "pool:default", with the ids of the pool and of the default one at
// that time. Once there is a newer default, such as the next tournament, it takes over.
const STORAGE_KEY = 'typerek.pool'

function lastOpened(): string[] {
  try {
    return localStorage.getItem(STORAGE_KEY)?.split(':') ?? []
  } catch {
    return []
  }
}

// Keeps the pool in scope on the pages that are not about any. Opening a page of the pool that
// is remembered already does not count as choosing it again, `chosen` by the viewer does.
export function rememberPool(pools: Pool[], id: number, chosen = false) {
  if (!chosen && lastOpened()[0] === String(id)) return
  try {
    localStorage.setItem(STORAGE_KEY, `${id}:${defaultPool(pools)?.id}`)
  } catch {
    // Best effort; without it the default pool is used.
  }
}

// The pool to show where the address does not name one.
export function initialPool(pools: Pool[]): Pool | undefined {
  const fallback = defaultPool(pools)
  const [id, knownDefault] = lastOpened()
  const last = knownDefault === String(fallback?.id) ? pools.find((pool) => String(pool.id) === id) : undefined
  return last ?? fallback
}

function useScopedPool(): { poolId: string | undefined; pool: Pool | undefined } {
  const chosenId = useMatch('/pools/:poolId/*')?.params.poolId
  const { data: pools = [] } = usePools()
  const pool = chosenId === undefined ? initialPool(pools) : pools.find(({ id }) => String(id) === chosenId)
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
