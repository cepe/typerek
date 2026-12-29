import { useMemo } from 'react'
import { useMatch } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import type { Pool, PoolRef } from '@/api/types'

// Pages under /pools/:poolId show that pool (a group of players competing in one
// tournament); the same pages without the prefix show the newest one.
export interface PoolScope {
  poolId: string | undefined
  // In-app path of a page within this scope.
  path: (to: string) => string
  // API path of a resource within this scope.
  api: (path: string) => string
  // React Query key of a resource within this scope.
  key: (key: readonly unknown[]) => readonly unknown[]
}

export function poolScope(poolId: string | undefined): PoolScope {
  if (poolId === undefined) {
    return { poolId, path: (to) => to, api: (path) => path, key: (key) => key }
  }
  return {
    poolId,
    path: (to) => `/pools/${poolId}${to}`,
    api: (path) => `${path}?pool=${encodeURIComponent(poolId)}`,
    key: (key) => [...key, { pool: poolId }],
  }
}

export function usePoolScope(): PoolScope {
  const poolId = useMatch('/pools/:poolId/*')?.params.poolId
  return useMemo(() => poolScope(poolId), [poolId])
}

// The pool in scope, once loaded.
export function useCurrentPool(): Pool | undefined {
  const { poolId } = usePoolScope()
  const { data: pools } = usePools()
  return poolId === undefined ? pools?.[0] : pools?.find((pool) => String(pool.id) === poolId)
}

// "Euro 2024", or "Euro 2024 · friends" when a tournament had more than one pool.
export function poolTitle({ tournament, name }: PoolRef): string {
  return name ? `${tournament} · ${name}` : tournament
}
