import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import api, { getToken, setToken } from '@/api/client'
import type { AuthResult, CurrentUser } from '@/api/types'

interface AuthState {
  user: CurrentUser | null
  loading: boolean
  // There is a session, but the server could not be asked about it.
  unreachable: boolean
  isAuthenticated: boolean
  isAdmin: boolean
  signIn: (username: string, password: string) => Promise<void>
  applyAuth: (result: AuthResult) => void
  signOut: () => void
  refresh: () => Promise<void>
  // Merge fields into the cached user without a round trip — used after a write
  // that already returns the updated slice (e.g. saving settings), so we avoid a
  // full, slow GET /me just to learn what we just changed.
  patchUser: (partial: Partial<CurrentUser>) => void
}

const AuthContext = createContext<AuthState | undefined>(undefined)

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<CurrentUser | null>(null)
  const [loading, setLoading] = useState(true)
  const [unreachable, setUnreachable] = useState(false)
  const queryClient = useQueryClient()

  const loadMe = useCallback(async () => {
    if (!getToken()) {
      setUser(null)
      setLoading(false)
      return
    }
    setUnreachable(false)
    try {
      const data = await api.get<CurrentUser>('/me')
      setUser(data)
    } catch {
      // The API client has dropped the token if it was rejected. Otherwise the server
      // is just unreachable, which is no reason to sign anyone out.
      setUnreachable(getToken() !== null)
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    void loadMe()
  }, [loadMe])

  // The API client clears the token and dispatches this on any 401.
  useEffect(() => {
    const onUnauthorized = () => {
      setUser(null)
      queryClient.clear()
    }
    window.addEventListener('auth:unauthorized', onUnauthorized)
    return () => window.removeEventListener('auth:unauthorized', onUnauthorized)
  }, [queryClient])

  const applyAuth = useCallback((result: AuthResult) => {
    setToken(result.token)
    // What the previous user has seen is not for this one.
    queryClient.clear()
    setUnreachable(false)
    setUser(result.user)
  }, [queryClient])

  const signIn = useCallback(async (username: string, password: string) => {
    const data = await api.post<AuthResult>('/auth/login', { username, password })
    applyAuth(data)
  }, [applyAuth])

  const signOut = useCallback(() => {
    void api.post('/auth/logout').catch(() => undefined)
    setToken(null)
    setUser(null)
    queryClient.clear()
  }, [queryClient])

  const refresh = useCallback(async () => {
    const data = await api.get<CurrentUser>('/me')
    setUser(data)
  }, [])

  const patchUser = useCallback((partial: Partial<CurrentUser>) => {
    setUser((prev) => (prev ? { ...prev, ...partial } : prev))
  }, [])

  const value: AuthState = {
    user,
    loading,
    unreachable,
    isAuthenticated: user !== null,
    isAdmin: user?.admin ?? false,
    signIn,
    applyAuth,
    signOut,
    refresh,
    patchUser,
  }

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>
}

export function useAuth(): AuthState {
  const ctx = useContext(AuthContext)
  if (!ctx) throw new Error('useAuth must be used within an AuthProvider')
  return ctx
}
