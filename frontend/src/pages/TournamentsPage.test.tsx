// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import TournamentsPage from './TournamentsPage'

const { viewer, remove } = vi.hoisted(() => ({ viewer: { isAdmin: false, invitesTo: 0, manages: 0 }, remove: vi.fn(async () => null) }))
const pool = (id: number, tournament: string, joined: boolean, has_bets = true) => ({
  id, tournament, name: null, joined, has_bets, open: false, matches: 51, finished_matches: 51, players: 9, rewarded_positions: 3, podium: [],
})
const pools = [pool(2, 'Missed', false, false), pool(1, 'Played', true)]

vi.mock('@/api/client', () => ({ apiErrorMessage: String, default: { delete: remove, get: async () => pools.map((pool) => ({ ...pool, can_invite: viewer.isAdmin || viewer.invitesTo === pool.id, can_manage_matches: viewer.isAdmin || viewer.manages === pool.id })) } }))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => viewer }))

afterEach(cleanup)

async function listed(isAdmin: boolean, invitesTo = 0, manages = 0) {
  Object.assign(viewer, { isAdmin, invitesTo, manages })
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

it('lists the tournaments the viewer played in', async () => {
  expect(await listed(false)).toEqual(['Played'])
})

it('lets administrators reach the other ones too', async () => {
  expect(await listed(true)).toEqual(['Played', 'Missed'])
})

it('lets those who invite people reach their league even if they do not play in it', async () => {
  expect(await listed(false, 2)).toEqual(['Played', 'Missed'])
})

it('lets those who manage the matches reach a tournament they did not play in', async () => {
  expect(await listed(false, 0, 2)).toEqual(['Played', 'Missed'])
})

it('closes the form when editing is cancelled', async () => {
  // Newer browsers return a promise here.
  Element.prototype.scrollIntoView = (async () => {}) as unknown as Element['scrollIntoView']
  await listed(true)
  fireEvent.click(screen.getByLabelText('Edytuj Played'))
  fireEvent.click(screen.getByText('Anuluj'))
  expect(screen.queryByText('Anuluj')).toBeNull()
  expect(screen.getByText('Played')).toBeTruthy()
})

it('marks the chosen tournament', async () => {
  await listed(true)
  expect(screen.getByText('Wybrany').closest('section')?.textContent).toContain('Played')
})

it('lets administrators delete a tournament only as long as it has no bets', async () => {
  vi.stubGlobal('confirm', () => true)
  await listed(true)
  expect(screen.queryByLabelText('Usuń Played')).toBeNull()
  fireEvent.click(screen.getByLabelText('Usuń Missed'))
  await waitFor(() => expect(remove).toHaveBeenCalledWith('/pools/2'))
  vi.unstubAllGlobals()
})
