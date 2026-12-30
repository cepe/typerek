import { Navigate, Outlet, useLocation } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import { ErrorBox, Loading } from '@/components/Status'
import { useCurrentPool, usePoolScope } from '@/lib/pool'

// Adds the default pool to an address without one, such as /matches.
export function DefaultPool() {
  const { pathname, search } = useLocation()
  const { path } = usePoolScope()
  return <Navigate to={path(pathname) + search} replace />
}

// Shows the pages of a pool once it is known which one they are about.
export default function PoolGate() {
  const { data: pools, isError } = usePools()
  const pool = useCurrentPool()
  if (pools?.length === 0) return <Navigate to="/tournaments" replace />
  if (pool) return <Outlet />
  return isError || pools ? <ErrorBox /> : <Loading />
}
