import { Navigate, Outlet, useLocation } from 'react-router-dom'
import Layout from '@/components/Layout'
import { useAuth } from './AuthContext'

export default function ProtectedRoute() {
  const { isAuthenticated, loading, unreachable } = useAuth()
  const location = useLocation()

  if (loading) {
    return (
      <div className="flex min-h-screen items-center justify-center text-muted">
        <i className="fas fa-spinner fa-spin text-2xl" aria-hidden="true" />
      </div>
    )
  }

  if (unreachable) {
    return (
      <div className="flex min-h-screen flex-col items-center justify-center gap-4 text-muted">
        <p>Brak połączenia z serwerem.</p>
        <button type="button" className="btn btn-brand" onClick={() => window.location.reload()}>
          Spróbuj ponownie
        </button>
      </div>
    )
  }

  if (!isAuthenticated) {
    return <Navigate to="/sign-in" replace state={{ from: location }} />
  }

  return (
    <Layout>
      <Outlet />
    </Layout>
  )
}
