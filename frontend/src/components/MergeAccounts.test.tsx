// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import PlayerPage from '@/pages/PlayerPage'

const { viewer, api } = vi.hoisted(() => {
  const side = (id: number, username: string) => ({
    id, username, admin: false, active: true,
    seasons: [{ pool: { id, tournament: `Euro ${id}`, name: null }, username, has_bets: true }],
  })
  const accounts = [side(2016, 'old'), side(2028, 'new')]
  return {
    viewer: { isAdmin: true, user: { id: 1 }, refresh: vi.fn() },
    api: {
      get: vi.fn(async (path: string) => {
        if (path === '/pools') return []
        if (path === '/users') return accounts
        if (path.endsWith('/merges/latest')) return path.includes('2028') ? { id: 7, kept_username: 'newer', removed_username: 'older' } : null
        const [, id, other] = path.match(/^\/users\/(\d+)\/merge-plan\?with=(\d+)$/) ?? []
        if (id) {
          const find = (wanted: string) => accounts.find((account) => account.id === Number(wanted))
          return { kept: find(id), removed: find(other), username: 'new', can_swap: true }
        }
        const user = accounts.find((account) => path === `/users/${account.id}/career`)
        return { user, seasons: [] }
      }),
      post: vi.fn(async () => ({ id: 2028, username: 'new' })),
      delete: vi.fn(async () => ({ id: 9, username: 'older' })),
    },
  }
})
vi.mock('@/api/client', () => ({ default: api, apiErrorMessage: String }))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => viewer }))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
  viewer.isAdmin = true
})

function open(id: number) {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter initialEntries={[`/players/${id}`]}>
        <Routes>
          <Route path="/players/:id" element={<PlayerPage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

it('merges the chosen accounts after showing what will happen, and opens the one that stays', async () => {
  open(2016)
  fireEvent.click(await screen.findByText('Połącz z innym kontem'))
  await screen.findByRole('option', { name: 'new' })
  fireEvent.change(screen.getByLabelText('Drugie konto tej samej osoby'), { target: { value: '2028' } })
  await screen.findByText(/zamiast old/)
  expect(screen.getByText(/Hasło konta new przestanie działać/)).toBeTruthy()

  fireEvent.click(screen.getByText('Zostaw drugie konto'))
  await screen.findByText(/Hasło konta old przestanie działać/)
  fireEvent.click(screen.getByText('Połącz konta'))
  await waitFor(() => expect(api.post).toHaveBeenCalledWith('/users/2028/merges', { removed: 2016 }))
  await screen.findByRole('heading', { name: 'new' })
})

it('makes the plan again when the accounts have changed in the meantime', async () => {
  api.post.mockRejectedValueOnce('Konta zmieniły się')
  open(2016)
  fireEvent.click(await screen.findByText('Połącz z innym kontem'))
  await screen.findByRole('option', { name: 'new' })
  fireEvent.change(screen.getByLabelText('Drugie konto tej samej osoby'), { target: { value: '2028' } })
  await screen.findByText(/zamiast old/)
  const plans = () => api.get.mock.calls.flat().filter((path) => path.includes('merge-plan')).length
  const before = plans()
  fireEvent.click(screen.getByText('Połącz konta'))
  await screen.findByText('Konta zmieniły się')
  await waitFor(() => expect(plans()).toBe(before + 1))
  fireEvent.click(screen.getByText('Zostaw drugie konto'))
  await waitFor(() => expect(screen.queryByText('Konta zmieniły się')).toBeNull())
})

it('undoes the latest merge', async () => {
  const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true)
  open(2028)
  fireEvent.click(await screen.findByText('Cofnij połączenie: newer + older'))
  await screen.findByText(/older jest znów osobnym kontem/)
  expect(confirm.mock.calls[0][0]).toContain('z new na newer')
  expect(api.delete).toHaveBeenCalledWith('/users/2028/merges/7')
})

it('is there only for admins', async () => {
  viewer.isAdmin = false
  open(2028)
  await screen.findByRole('heading', { name: 'new' })
  expect(screen.queryByText('Połącz z innym kontem')).toBeNull()
  expect(api.get.mock.calls.flat().some((path) => path.includes('merge'))).toBe(false)
})
