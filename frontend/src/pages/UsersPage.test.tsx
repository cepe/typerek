// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import PoolGate from '@/components/PoolGate'
import PlayersPage from './PlayersPage'
import UsersPage from './UsersPage'

const { viewer, post, put, remove } = vi.hoisted(() => ({
  viewer: { isAdmin: false, user: { id: 1 } },
  post: vi.fn(async (_path: string, _body?: unknown) => ({ user: { username: 'new' }, url: 'http://link', token: 't' })),
  put: vi.fn(async () => ({})),
  remove: vi.fn(async () => ({})),
}))
const user = (id: number, username: string, active: boolean, fin: boolean | null, other = {}) => ({
  id, username, active, fin, admin: false, has_bets: false, inviter: false, scorekeeper: false, invited_by: null, ...other,
})
const users = [
  user(2, 'Player', true, false, { has_bets: true }), user(3, 'Former', false, null), user(4, 'Elsewhere', true, null),
  user(5, 'Boss', false, true, { admin: true }), user(6, 'Pending', false, false),
]
const pools = [{ id: 9, tournament: 'Euro 2028', name: 'other' }, { id: 8, tournament: 'Euro 2028', name: 'mine' }]

vi.mock('@/api/client', () => ({
  default: {
    get: async (path: string) =>
      path === '/pools' ? pools.map((pool) => ({ ...pool, open: true, players: 1, can_invite: viewer.isAdmin || pool.id === 8 })) : users,
    post,
    put,
    delete: remove,
  },
  apiErrorMessage: String,
}))
vi.mock('@/auth/AuthContext', () => ({ useAuth: () => viewer }))

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn()
  vi.stubGlobal('confirm', () => true)
})
afterEach(() => {
  cleanup()
  vi.clearAllMocks()
  vi.unstubAllGlobals()
})

async function open(path: string, isAdmin: boolean) {
  viewer.isAdmin = isAdmin
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/users" element={<UsersPage />} />
          <Route path="/pools/:poolId" element={<PoolGate />}>
            <Route path="users" element={<PlayersPage />} />
          </Route>
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
  await screen.findByText('Player')
}

function row(username: string) {
  return within(screen.getByText(username).closest<HTMLElement>('.user-row, .account-row')!)
}
const actions = (username: string) => row(username).queryAllByRole('button').map((button) => button.textContent?.trim())

const find = (login: string) => fireEvent.change(screen.getByLabelText('Dodaj gracza'), { target: { value: login } })

it('leads those who add players to their own league, with no way into other accounts', async () => {
  await open('/users', false)
  expect(actions('Player')).toEqual(['Niepotwierdzony'])
  expect(actions('Boss')).toEqual(['Potwierdzony', 'Usuń'])
  expect(actions('Pending')).toEqual(['Niepotwierdzony', 'Link', 'Usuń'])
  // The others stay out of sight until they are looked for.
  expect(screen.queryByText('Former')).toBeNull()
  find('former')
  expect(actions('Former')).toEqual(['Dodaj'])
})

it('lets administrators give roles', async () => {
  await open('/pools/8/users', true)
  expect(actions('Player')).toEqual(['Zaprasza', 'Mecze i wyniki', 'Niepotwierdzony'])
  find('Elsewhere')
  expect(actions('Elsewhere')).toEqual(['Zaprasza', 'Mecze i wyniki', 'Dodaj'])
  // There is no need for another account.
  expect(screen.queryByText('Załóż konto i dodaj')).toBeNull()
})

it('shows those who help without playing', async () => {
  users.push(user(7, 'Helper', true, null, { inviter: true }))
  await open('/pools/8/users', true)
  users.pop()
  expect(actions('Helper')).toEqual(['Zaprasza', 'Mecze i wyniki', 'Dodaj'])
})

it('adds and removes players', async () => {
  await open('/pools/8/users', false)
  find('Former')
  fireEvent.click(row('Former').getByText('Dodaj'))
  await waitFor(() => expect(put).toHaveBeenCalledWith('/users/3/participation?pool=8'))
  await waitFor(() => expect(row('Pending').getByText('Usuń').closest('button')!.disabled).toBe(false))
  fireEvent.click(row('Pending').getByText('Usuń'))
  await waitFor(() => expect(remove).toHaveBeenCalledWith('/users/6/participation?pool=8'))
})

it('adds everyone from another tournament apart from adding one person', async () => {
  await open('/pools/8/users', true)
  expect(screen.queryByText('Dodaj wszystkich')).toBeNull()
  fireEvent.click(screen.getByText('Dodaj graczy z innego turnieju'))
  expect(screen.queryByLabelText('Dodaj gracza')).toBeNull()
  fireEvent.click(screen.getByText('Dodaj wszystkich'))
  await waitFor(() => expect(post).toHaveBeenCalledWith('/users/add-players?pool=8', { from: 9 }))
  fireEvent.click(screen.getByText('Zamknij'))
  expect(screen.getByLabelText('Dodaj gracza')).toBeTruthy()
})

it('adds a new person to the league on the page', async () => {
  await open('/pools/8/users', false)
  find(' new ')
  fireEvent.click(screen.getByText('Załóż konto i dodaj'))
  await waitFor(() => expect(post).toHaveBeenCalledWith('/users?pool=8', { username: 'new', to_pool: true }))
  expect(await screen.findByText('http://link')).toBeTruthy()
})

it('has all accounts for administrators, and invites to the platform only unless told otherwise', async () => {
  await open('/users', true)
  expect(actions('Player')).toEqual(['Hasło', 'Usuń'])
  expect(actions('Former')).toEqual(['Link', 'Usuń'])
  expect(screen.getAllByTitle('Admin').map((link) => link.textContent)).toEqual(['Boss'])
  const invite = (username: string) => {
    fireEvent.change(screen.getByLabelText('Login nowej osoby'), { target: { value: username } })
    fireEvent.click(screen.getByText('Zaproś do Typerka'))
  }
  invite('a')
  await waitFor(() => expect(post).toHaveBeenCalledWith('/users', { username: 'a', to_pool: false }))
  await screen.findByText('http://link')
  fireEvent.change(screen.getByLabelText('Dodaj od razu do'), { target: { value: '9' } })
  invite('b')
  await waitFor(() => expect(post).toHaveBeenCalledWith('/users?pool=9', { username: 'b', to_pool: true }))
  fireEvent.change(screen.getByLabelText('Szukaj'), { target: { value: 'FORM' } })
  expect(screen.queryByText('Player')).toBeNull()
  expect(screen.getByText('Former')).toBeTruthy()
})

it('lists the links of players who have no password', async () => {
  const writeText = vi.fn(async (_text: string) => {})
  vi.stubGlobal('navigator', { clipboard: { writeText } })
  post.mockResolvedValueOnce([
    { user: { id: 6, username: 'Pending' }, url: 'http://one' }, { user: { id: 7, username: 'Removed' }, url: 'http://two' },
  ] as never)
  await open('/pools/8/users', false)
  expect(screen.getByText(/nie mają jeszcze hasła: 1/)).toBeTruthy()
  fireEvent.click(screen.getByText('Pokaż wszystkie linki'))
  fireEvent.click(await screen.findByLabelText('Kopiuj link: Pending'))
  await screen.findByText('Skopiowano')
  fireEvent.click(screen.getByText('Kopiuj całą listę'))
  await screen.findByText('Skopiowano listę')
  // Links of those who no longer play are left out.
  expect(screen.queryByText('Removed')).toBeNull()
  expect(post).toHaveBeenCalledWith('/users/invitation-links?pool=8')
  expect(writeText.mock.calls).toEqual([['http://one'], ['Pending: http://one']])
})

it('says when someone has no link on the list yet', async () => {
  post.mockResolvedValueOnce([] as never)
  await open('/pools/8/users', false)
  fireEvent.click(screen.getByText('Pokaż wszystkie linki'))
  expect(await screen.findByText(/brakuje linków \(osób: 1\)/)).toBeTruthy()
})
