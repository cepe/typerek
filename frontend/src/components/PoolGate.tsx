import { Navigate, Outlet } from 'react-router-dom'
import { usePools } from '@/api/hooks'
import { ErrorBox, Loading } from '@/components/Status'
import { useCurrentPool } from '@/lib/pool'

// Shows the pages of a pool once it is known which one they are about.
export default function PoolGate() {
  const { data: pools, isError } = usePools()
  const pool = useCurrentPool()
  if (pools?.length === 0) return <Navigate to="/tournaments" replace />
  if (isError || (pools && !pool)) return <ErrorBox />
  return pool ? <Outlet /> : <Loading />
}
