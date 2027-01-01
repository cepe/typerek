// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { Link, MemoryRouter, Route, Routes, useLocation } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import PoolGate, { DefaultPool } from './PoolGate'
import PoolSwitcher from './PoolSwitcher'

const pools = [
  { id: 2, tournament: 'Euro 2028', joined: true, can_invite: true },
  { id: 1, tournament: 'Euro 2024', joined: true, can_invite: false },
]
vi.mock('@/api/client', () => ({ default: { get: async () => pools } }))

afterEach(() => {
  cleanup()
  localStorage.clear()
})

const Page = () => <p>{useLocation().pathname}</p>

async function open(path: string) {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <PoolSwitcher />
        <Link to="/settings">Settings</Link>
        <Link to="/matches">Matches</Link>
        <Routes>
          <Route path="/settings" element={<Page />} />
          <Route path="/pools/:poolId" element={<PoolGate />}>
            <Route path="*" element={<Page />} />
          </Route>
          <Route element={<PoolGate />}>
            <Route path="/matches" element={<DefaultPool />} />
          </Route>
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
  return screen.findByRole<HTMLSelectElement>('combobox')
}

it('keeps the chosen tournament on and after pages that are about none', async () => {
  const select = await open('/matches')
  await screen.findByText('/pools/2/matches')
  fireEvent.change(select, { target: { value: '1' } })
  await screen.findByText('/pools/1/matches')
  fireEvent.click(screen.getByText('Settings'))
  await screen.findByText('/settings')
  expect(screen.getByRole<HTMLSelectElement>('combobox').value).toBe('1')
  fireEvent.click(screen.getByText('Matches'))
  await screen.findByText('/pools/1/matches')
})

it('opens the same kind of page, as far as the other tournament has it', async () => {
  for (const [from, to] of [
    ['/pools/2/ranking', '/pools/1/ranking'],
    ['/pools/2/matches/7', '/pools/1/matches'],
    ['/pools/2/users', '/pools/1/ranking'],
    ['/pools/2/users/5', '/pools/1/ranking'],
  ]) {
    fireEvent.change(await open(from), { target: { value: '1' } })
    await screen.findByText(to)
    cleanup()
  }
})
