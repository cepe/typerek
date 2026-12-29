import { useMemo } from 'react'
import { useMatch } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import type { Pool, PoolRef } from '@/api/types'

// Pages under /pools/:poolId show that pool (a group of players competing in one
// tournament); the same pages without the prefix show the newest one.
export interface PoolScope {
  // In-app path of a page, staying under the same prefix.
  path: (to: string) => string
  // API path of a resource of the pool. It always names the pool, so that a page left
  // open keeps to its pool when a newer one appears.
  api: (path: string) => string
  // React Query key of a resource of the pool.
  key: (key: readonly unknown[]) => readonly unknown[]
}

export function poolScope(prefix: string, poolId: string | undefined): PoolScope {
  return {
    path: (to) => `${prefix}${to}`,
    api: (path) => (poolId === undefined ? path : `${path}?pool=${encodeURIComponent(poolId)}`),
    key: (key) => [...key, { pool: poolId }],
  }
}

function useScopedPool(): { chosenId: string | undefined; pool: Pool | undefined } {
  const chosenId = useMatch('/pools/:poolId/*')?.params.poolId
  const { data: pools } = usePools()
  const pool = chosenId === undefined ? pools?.[0] : pools?.find(({ id }) => String(id) === chosenId)
  return { chosenId, pool }
}

export function usePoolScope(): PoolScope {
  const { chosenId, pool } = useScopedPool()
  const poolId = chosenId ?? pool?.id.toString()
  return useMemo(
    () => poolScope(chosenId === undefined ? '' : `/pools/${chosenId}`, poolId),
    [chosenId, poolId],
  )
}

// The pool in scope, once loaded.
export function useCurrentPool(): Pool | undefined {
  return useScopedPool().pool
}

// "Euro 2024", or "Euro 2024 · friends" when a tournament had more than one pool.
export function poolTitle({ tournament, name }: PoolRef): string {
  return name ? `${tournament} · ${name}` : tournament
}
