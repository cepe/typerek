// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter, Navigate, Route, Routes } from 'react-router-dom'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import Layout from './Layout'
import PoolGate, { DefaultPool } from './PoolGate'
import { useCurrentPool } from '@/lib/pool'

const server = vi.hoisted(() => ({ pools: [] as { id: number; tournament: string; joined: boolean; invited: boolean }[] }))

vi.mock('@/api/client', () => ({
  default: {
    get: async (path: string) => (path === '/pools' ? server.pools : { entries: [] }),
    post: async (path: string) => {
      server.pools = path.endsWith('/join')
        ? server.pools.map((pool) => ({ ...pool, joined: true, invited: false }))
        : server.pools.filter(({ invited }) => !invited)
    },
  },
  apiErrorMessage: String,
}))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => ({ user: { id: 1 }, isAdmin: false }) }))

beforeEach(() => {
  server.pools = [
    { id: 2, tournament: 'Euro 2028', joined: false, invited: true },
    { id: 1, tournament: 'Euro 2024', joined: true, invited: false },
  ]
  vi.stubGlobal('confirm', () => true)
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

function Page() {
  return <p>Pool {useCurrentPool()?.id}</p>
}

function open() {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <Layout>
          <Routes>
            <Route path="/" element={<Navigate to="/matches" replace />} />
            <Route path="/pools/:poolId" element={<PoolGate />}>
              <Route path="matches" element={<Page />} />
            </Route>
            <Route element={<PoolGate />}>
              <Route path="/matches" element={<DefaultPool />} />
            </Route>
          </Routes>
        </Layout>
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

it('goes back to the league the viewer plays in when they decline', async () => {
  open()
  await screen.findByText('Pool 2')
  fireEvent.click(screen.getByText('Odrzuć'))
  await screen.findByText('Pool 1')
  expect(screen.queryByText('Odrzuć')).toBeNull()
})

it('stays in the league when they join', async () => {
  open()
  fireEvent.click(await screen.findByText('Dołącz'))
  await vi.waitFor(() => expect(screen.queryByText('Dołącz')).toBeNull())
  expect(screen.getByText('Pool 2')).toBeTruthy()
})
