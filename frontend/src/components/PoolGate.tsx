import { useEffect } from 'react'
import { Navigate, Outlet, useLocation } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import { ErrorBox, Loading } from '@/components/Status'
import { rememberPool, useCurrentPool, usePoolScope } from '@/lib/pool'

// Adds the pool opened last to an address without one, such as /matches.
export function DefaultPool() {
  const { pathname, search } = useLocation()
  const { path } = usePoolScope()
  return <Navigate to={path(pathname) + search} replace />
}

// Shows the pages of a pool once it is known which one they are about. One that the viewer
// cannot see, for instance because they have been removed from it, leads home.
export default function PoolGate() {
  const { data: pools, isError } = usePools()
  const pool = useCurrentPool()
  useEffect(() => {
    if (pools && pool) rememberPool(pools, pool.id)
  }, [pools, pool])
  if (pools?.length === 0) return <Navigate to="/tournaments" replace />
  if (pool) return <Outlet />
  if (pools) return <Navigate to="/" replace />
  return isError ? <ErrorBox /> : <Loading />
}
