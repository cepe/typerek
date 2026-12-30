// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import UsersPage, { NewestPoolUsers } from './UsersPage'

const { viewer, post } = vi.hoisted(() => ({
  viewer: { isAdmin: false, user: { id: 1 } },
  post: vi.fn(async (_path: string, _body?: unknown) => ({
    user: { username: 'new' }, pool: { id: 8, tournament: 'Euro 2028', name: 'mine' }, url: 'http://link', token: 't',
  })),
}))
const user = (id: number, username: string, active: boolean, fin: boolean | null, admin = false) => ({
  id, username, active, fin, admin, invited: false, inviter: false, scorekeeper: false, invited_by: null,
})
const users = [
  user(2, 'Player', true, false), user(3, 'Former', false, null), user(4, 'Elsewhere', true, null), user(5, 'Boss', false, null, true),
  { ...user(6, 'Pending', false, null), invited: true },
]
const pools = [{ id: 9, tournament: 'Euro 2028', name: 'other' }, { id: 8, tournament: 'Euro 2028', name: 'mine' }]

vi.mock('@/api/client', () => ({
  default: {
    get: async (path: string) =>
      path === '/pools' ? pools.map((pool) => ({ ...pool, open: true, players: 0, can_invite: viewer.isAdmin || pool.id === 8 })) : users,
    post,
  },
  apiErrorMessage: String,
}))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => viewer }))

afterEach(() => {
  cleanup()
  post.mockClear()
})

async function open(isAdmin: boolean) {
  viewer.isAdmin = isAdmin
  Element.prototype.scrollIntoView = vi.fn()
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter initialEntries={['/users']}>
        <Routes>
          <Route path="/users" element={<NewestPoolUsers />} />
          <Route path="/pools/:poolId/users" element={<UsersPage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
  await screen.findByText('Player')
}

function actions(username: string) {
  const row = screen.getByText(username).closest<HTMLElement>('.user-row')!
  return within(row).getAllByRole('button').map((button) => button.textContent?.trim())
}

it('shows those who invite people their own league and no way into active accounts', async () => {
  await open(false)
  expect(screen.getAllByRole('option').map((option) => option.textContent)).toEqual(['Euro 2028 · mine'])
  expect(actions('Player')).toHaveLength(1)
  expect(actions('Former')).toEqual(['Zaproś', 'Link'])
  expect(actions('Elsewhere')).toEqual(['Zaproś'])
  expect(actions('Boss')).toEqual(['Zaproś'])
})

it('lets administrators give roles, reset passwords and delete accounts', async () => {
  await open(true)
  expect(screen.getAllByRole('option')).toHaveLength(2)
  expect(actions('Player')).toEqual(expect.arrayContaining(['Zaprasza', 'Mecze i wyniki', 'Hasło', 'Usuń']))
  expect(actions('Former')).not.toContain('Zaprasza')
})

it('invites to the league on the page', async () => {
  await open(false)
  fireEvent.change(screen.getByLabelText('Login'), { target: { value: 'new' } })
  fireEvent.click(screen.getByText('Generuj zaproszenie'))
  await waitFor(() => expect(post).toHaveBeenCalledWith('/users?pool=8', { username: 'new', to_pool: true }))
  expect(await screen.findByText(/Zaproszenie do: Euro 2028 · mine · new/)).toBeTruthy()
})

it('gives a link right away when inviting someone who has no password', async () => {
  await open(false)
  fireEvent.click(within(screen.getByText('Former').closest<HTMLElement>('.user-row')!).getByText('Zaproś'))
  await waitFor(() => expect(post.mock.calls.map(([path]) => path)).toEqual([
    '/users/3/invitation?pool=8', '/users/3/resend-invitation?pool=8',
  ]))
})

it('lists the links of those invited who have no password', async () => {
  const writeText = vi.fn(async (_text: string) => {})
  vi.stubGlobal('navigator', { clipboard: { writeText } })
  post.mockResolvedValueOnce([
    { user: { id: 6, username: 'Pending' }, url: 'http://one' }, { user: { id: 7, username: 'Withdrawn' }, url: 'http://two' },
  ] as never)
  await open(false)
  expect(screen.getByText(/nie mają jeszcze hasła: 1/)).toBeTruthy()
  fireEvent.click(screen.getByText('Pokaż wszystkie linki'))
  fireEvent.click(await screen.findByLabelText('Kopiuj link: Pending'))
  await screen.findByText('Skopiowano')
  fireEvent.click(screen.getByText('Kopiuj całą listę'))
  await screen.findByText('Skopiowano listę')
  // Links of those who are no longer invited are left out.
  expect(screen.queryByText('Withdrawn')).toBeNull()
  expect(post).toHaveBeenCalledWith('/users/invitation-links?pool=8')
  expect(writeText.mock.calls).toEqual([['http://one'], ['Pending: http://one']])
  vi.unstubAllGlobals()
})

it('says when someone has no link on the list yet', async () => {
  post.mockResolvedValueOnce([] as never)
  await open(false)
  fireEvent.click(screen.getByText('Pokaż wszystkie linki'))
  expect(await screen.findByText(/brakuje linków \(osób: 1\)/)).toBeTruthy()
})
