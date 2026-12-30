// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import TournamentsPage from './TournamentsPage'

const { viewer } = vi.hoisted(() => ({ viewer: { isAdmin: false } }))
const pool = (id: number, tournament: string, joined: boolean, open: boolean) => ({
  id, tournament, name: null, joined, open, matches: 51, finished_matches: 51, players: 9, rewarded_positions: 3, podium: [],
})
const pools = [pool(3, 'Open', false, true), pool(2, 'Missed', false, false), pool(1, 'Played', true, false)]

vi.mock('@/api/client', () => ({ default: { get: async () => pools } }))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => viewer }))

afterEach(cleanup)

async function listed(isAdmin: boolean) {
  viewer.isAdmin = isAdmin
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <TournamentsPage />
      </MemoryRouter>
    </QueryClientProvider>,
  )
  await screen.findByText('Played')
  return screen.getAllByRole('link').map((link) => link.textContent)
}

it('lists the tournaments the viewer played in or can still join', async () => {
  expect(await listed(false)).toEqual(['Open', 'Played'])
})

it('lets administrators reach the other ones too', async () => {
  expect(await listed(true)).toEqual(['Open', 'Played', 'Missed'])
})
