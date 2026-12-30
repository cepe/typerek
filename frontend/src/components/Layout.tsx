import { useState, type ReactNode } from 'react'
import { Link, NavLink, useMatch, useNavigate } from 'react-router-dom'
import { useAuth } from '@/auth/AuthContext'
import { usePools, useRanking } from '@/api/hooks'
import PoolInvitation from '@/components/PoolInvitation'
import { pointsDisplay } from '@/lib/format'
import { poolTitle, useCurrentPool, usePoolScope } from '@/lib/pool'

// Header + top navigation + footer.
export default function Layout({ children }: { children: ReactNode }) {
  const { user, isAdmin, signOut } = useAuth()
  const navigate = useNavigate()
  const [open, setOpen] = useState(false)
  const { path } = usePoolScope()
  const onUsersPage = useMatch('/pools/:poolId/users') !== null
  const pool = useCurrentPool()
  const { data: pools } = usePools()
  const canInvite = isAdmin || pools?.some((other) => other.can_invite)
  const { data: ranking } = useRanking()
  const standing = ranking?.entries.find((entry) => entry.user.id === user?.id)

  const handleSignOut = () => {
    signOut()
    navigate('/sign-in', { replace: true })
  }

  const linkClass = ({ isActive }: { isActive: boolean }) => `nav-link${isActive ? ' nav-link-active' : ''}`

  // Mobile bottom tab bar links: a column-stacked icon + label, brand-tinted when
  // active.
  const bottomLinkClass = ({ isActive }: { isActive: boolean }) =>
    `flex flex-1 flex-col items-center justify-center gap-0.5 py-2 text-xs font-medium transition-colors ${
      isActive ? 'text-brand' : 'text-muted hover:text-ink'
    }`

  return (
    // Reserve space at the bottom on mobile so the fixed tab bar never covers the
    // footer or the last content row (plus the iOS home-indicator safe area).
    <div className="flex min-h-screen flex-col pb-[calc(4rem+env(safe-area-inset-bottom))] lg:pb-0">
      <header className="bg-header text-white shadow-sm">
        <nav className="container-app flex flex-wrap items-center justify-between gap-x-8 gap-y-2 py-3">
          <div className="flex w-full items-center justify-between lg:w-auto">
            <Link to="/" className="flex items-center gap-2 text-lg font-bold text-white hover:text-white">
              <i className="fas fa-futbol" aria-hidden="true" />
              Typerek <span className="font-normal opacity-80">{pool && poolTitle(pool)}</span>
            </Link>
            <button
              type="button"
              onClick={() => setOpen((value) => !value)}
              className="rounded-md p-2 hover:bg-white/10 lg:hidden"
              aria-label="Menu"
            >
              <i className="fas fa-bars text-xl" aria-hidden="true" />
            </button>
          </div>

          <div
            className={`${open ? '' : 'hidden'} w-full lg:flex lg:w-auto lg:flex-1 lg:items-center lg:justify-between`}
          >
            <ul className="flex flex-col gap-1 lg:flex-row lg:items-center" onClick={() => setOpen(false)}>
              <li>
                <NavLink to="/info" className={linkClass}>
                  <i className="fas fa-info-circle" aria-hidden="true" /> Informacje
                </NavLink>
              </li>
              <li>
                <NavLink to={path('/matches')} className={linkClass}>
                  <i className="fas fa-futbol" aria-hidden="true" /> Mecze
                </NavLink>
              </li>
              <li>
                <NavLink to={path('/ranking')} className={linkClass}>
                  <i className="fas fa-trophy" aria-hidden="true" /> Ranking
                </NavLink>
              </li>
              <li>
                <NavLink to="/tournaments" className={linkClass}>
                  <i className="fas fa-layer-group" aria-hidden="true" /> Turnieje
                </NavLink>
              </li>
              {/* The tools for running a league are icon-only on the desktop row (label + tooltip), so they
                  don't overflow the menu; the mobile dropdown still shows their labels. */}
              {canInvite && (
                <li>
                  <NavLink to="/users" className={linkClass({ isActive: onUsersPage })} title="Zaproszenia">
                    <i className="far fa-envelope" aria-hidden="true" />
                    <span className="lg:hidden">Zaproszenia</span>
                  </NavLink>
                </li>
              )}
              {isAdmin && (
                <li>
                  <NavLink to="/admin/push" className={linkClass} title="Powiadomienia">
                    <i className="fas fa-bullhorn" aria-hidden="true" />
                    <span className="lg:hidden">Powiadomienia</span>
                  </NavLink>
                </li>
              )}
            </ul>

            <div className="mt-2 flex items-center gap-1 border-t border-white/20 pt-2 lg:mt-0 lg:border-0 lg:pt-0">
              <div className="px-3 text-sm leading-tight text-white/90">
                <div className="font-semibold">
                  <i className="fas fa-user" aria-hidden="true" /> {user?.username}
                </div>
                {standing && (
                  <Link to={path('/ranking')} className="block text-xs text-white/70 hover:text-white">
                    {standing.position}. miejsce · {pointsDisplay(standing.points)} pkt
                  </Link>
                )}
              </div>
              <NavLink to="/settings" className={linkClass} onClick={() => setOpen(false)}>
                <i className="fas fa-cog" aria-hidden="true" /> Ustawienia
              </NavLink>
              <button type="button" onClick={handleSignOut} className="nav-link">
                <i className="fas fa-right-from-bracket" aria-hidden="true" /> Wyloguj
              </button>
            </div>
          </div>
        </nav>
      </header>

      <main className="container-app flex-1 py-6">
        {pools?.filter(({ invited }) => invited).map((invitedTo) => (
          <PoolInvitation key={invitedTo.id} pool={invitedTo} />
        ))}
        {children}
      </main>

      <footer className="border-t border-line/70 py-4 text-center text-xs text-muted">
        Typerek{pool && ` · ${poolTitle(pool)}`}
      </footer>

      {/* Mobile bottom tab bar: the two most-used views (Mecze, Ranking) under the
          thumb. Hidden on desktop (≥lg), where the top nav already carries them. */}
      <nav className="fixed inset-x-0 bottom-0 z-40 flex border-t border-line bg-raised pb-[env(safe-area-inset-bottom)] shadow-[0_-1px_3px_rgba(0,0,0,0.06)] lg:hidden">
        <NavLink to={path('/matches')} className={bottomLinkClass}>
          <i className="fas fa-futbol text-lg" aria-hidden="true" /> Mecze
        </NavLink>
        <NavLink to={path('/ranking')} className={bottomLinkClass}>
          <i className="fas fa-trophy text-lg" aria-hidden="true" /> Ranking
        </NavLink>
      </nav>
    </div>
  )
}
