import { Navigate, Route, Routes } from 'react-router-dom'
import ProtectedRoute from '@/auth/ProtectedRoute'
import LoginPage from '@/pages/LoginPage'
import InvitationPage from '@/pages/InvitationPage'
import HomePage from '@/pages/HomePage'
import MatchesPage from '@/pages/MatchesPage'
import MatchPage from '@/pages/MatchPage'
import MatchEditPage from '@/pages/MatchEditPage'
import RankingPage from '@/pages/RankingPage'
import VirtualPlayerPage from '@/pages/VirtualPlayerPage'
import SettingsPage from '@/pages/SettingsPage'
import AdminPushPage from '@/pages/AdminPushPage'
import TournamentsPage from '@/pages/TournamentsPage'
import PlayerPage from '@/pages/PlayerPage'
import MatchNewPage from '@/pages/MatchNewPage'
import UsersPage from '@/pages/UsersPage'
import UserProfilePage from '@/pages/UserProfilePage'
import PoolGate from '@/components/PoolGate'
import PwaReloadPrompt from '@/components/PwaReloadPrompt'
import { useWebMcp } from '@/webmcp/useWebMcp'
import { usePushSync } from '@/lib/usePushSubscription'

// The pages of a pool, used both under /pools/:poolId and, for the newest pool, without
// a prefix.
const poolRoutes = (
  <Route element={<PoolGate />}>
    <Route path="matches" element={<MatchesPage />} />
    <Route path="matches/new" element={<MatchNewPage />} />
    <Route path="matches/:id" element={<MatchPage />} />
    <Route path="matches/:id/edit" element={<MatchEditPage />} />
    <Route path="ranking" element={<RankingPage />} />
    <Route path="ranking/virtual/:key" element={<VirtualPlayerPage />} />
    <Route path="users/:id" element={<UserProfilePage />} />
  </Route>
)

export default function App() {
  useWebMcp()
  usePushSync()
  return (
    <>
      <PwaReloadPrompt />
      <Routes>
        {/* Public */}
        <Route path="/sign-in" element={<LoginPage />} />
        <Route path="/invitations/:token" element={<InvitationPage />} />

        {/* Authenticated (rendered inside the app Layout) */}
        <Route element={<ProtectedRoute />}>
          <Route path="/" element={<Navigate to="/matches" replace />} />
          <Route path="/info" element={<HomePage />} />
          <Route path="/pools/:poolId">
            <Route index element={<Navigate to="matches" replace />} />
            {poolRoutes}
          </Route>
          {poolRoutes}
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/admin/push" element={<AdminPushPage />} />
          <Route path="/users" element={<UsersPage />} />
          <Route path="/players/:id" element={<PlayerPage />} />
          <Route path="/tournaments" element={<TournamentsPage />} />
        </Route>

        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
    </>
  )
}
