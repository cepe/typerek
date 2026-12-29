// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import RankingBumpChart from './RankingBumpChart'
import RankingPointsChart from './RankingPointsChart'

const user = { id: 1, username: 'amy' }
const responses: Record<string, unknown> = {
  '/pools': [{ id: 7, tournament: 'Euro 2028', name: null }],
  '/ranking?pool=7': { entries: [], rewarded_positions: 1, perfect_score: 0, virtual_players: [] },
  '/ranking/history?pool=7': {
    matches: [{ id: 1, team_a: 'A', team_b: 'B', result_a: 1, result_b: 0, start: '2028-06-09T19:00:00Z' }],
    series: [{ user, positions: [1], points: [1.5] }],
  },
}

vi.mock('@/api/client', () => ({ default: { get: async (path: string) => responses[path] } }))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => ({ user }) }))
vi.mock('@/lib/settings', () => ({ useSettings: () => ({ favoriteUserIds: [] }) }))
vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })

afterEach(cleanup)

it.each([
  ['positions', RankingBumpChart],
  ['points', RankingPointsChart],
])('the chart of %s appears once its data has loaded', async (_, Chart) => {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <Chart enabled />
      </MemoryRouter>
    </QueryClientProvider>,
  )
  expect((await screen.findAllByText(/amy/)).length).toBeGreaterThan(0)
})
