// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import PoolGate from '@/components/PoolGate'
import MatchesBatchPage from './MatchesBatchPage'

const api = vi.hoisted(() => {
  const match = (id: number, team_a: string, started = false) => ({
    id, team_a, team_b: 'Dania', start: '2099-06-09T19:00:00Z', started, odds: { win_a: 1.5 },
  })
  return {
    match,
    get: vi.fn(async (path: string) =>
      path === '/pools'
        ? [{ id: 1, tournament: 'Euro 2028', name: null, can_manage_matches: true }]
        : { not_finished: [match(1, 'Polska'), match(2, 'Niemcy'), match(3, 'Trwa', true)], finished: [] },
    ),
    post: vi.fn(async (_path: string, { matches }: { matches: unknown[]; dry_run?: boolean }) =>
      matches.map((_, index): string => (index === 0 ? 'existing' : 'new')),
    ),
    put: vi.fn(async (): Promise<null> => null),
  }
})
vi.mock('@/api/client', () => ({ default: api, apiErrorMessage: String }))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

async function open() {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter initialEntries={['/pools/1/matches/batch']}>
        <Routes>
          <Route path="/pools/:poolId" element={<PoolGate />}>
            <Route path="matches/batch" element={<MatchesBatchPage />} />
          </Route>
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  )
  return screen.findByLabelText('Terminarz')
}

it('adds a schedule only after showing it', async () => {
  const text = await open()
  fireEvent.change(text, { target: { value: 'jutro; Polska; Dania' } })
  fireEvent.click(screen.getByText('Sprawdź'))
  expect(screen.getByText(/Linia 1/)).toBeTruthy()
  expect(api.post).not.toHaveBeenCalled()

  fireEvent.change(text, { target: { value: '2099-06-09 21:00; Polska; Dania\n2099-06-10 21:00; Nimecy; Dania; 2' } })
  fireEvent.click(screen.getByText('Sprawdź'))
  await screen.findByText('już jest, pominięty')
  expect(screen.getByText(/sprawdź pisownię: Nimecy/)).toBeTruthy()
  expect(api.post.mock.calls[0][1].dry_run).toBe(true)

  fireEvent.click(screen.getByText('Dodaj 1 mecz'))
  await screen.findByText(/Dodano: 1 mecz/)
  expect(api.post.mock.calls[1][1]).toEqual({
    matches: [
      { start: '2099-06-09T19:00:00.000Z', team_a: 'Polska', team_b: 'Dania' },
      { start: '2099-06-10T19:00:00.000Z', team_a: 'Nimecy', team_b: 'Dania', win_a: 2 },
    ],
  })
})

it('leaves out matches that may be there already unless told otherwise', async () => {
  const text = await open()
  api.post.mockResolvedValueOnce(['slot_taken', 'new'])
  fireEvent.change(text, { target: { value: '2099-07-01 21:00; Polska; Dania\n2099-07-02 21:00; Włochy; Dania' } })
  fireEvent.click(screen.getByText('Sprawdź'))
  await screen.findByText('Dodaj 1 mecz')
  const box = screen.getByLabelText('To inny mecz, dodaj go')
  fireEvent.click(box)
  await screen.findByText('Dodaj 2 mecze')
  fireEvent.click(box)
  fireEvent.click(await screen.findByText('Dodaj 1 mecz'))
  await waitFor(() => expect(api.post).toHaveBeenCalledTimes(2))
  expect(api.post.mock.calls[1][1].matches).toMatchObject([{ team_a: 'Włochy' }])
})

it('survives a date that is being typed', async () => {
  await open()
  const date = await screen.findByLabelText('Data, Polska – Dania')
  fireEvent.change(screen.getByLabelText('Kurs 1, Niemcy – Dania'), { target: { value: '2.125' } })
  fireEvent.change(date, { target: { value: '' } })
  expect(screen.getByText('Zapisz 2 mecze')).toBeTruthy()
  // The browser does not let the form through.
  expect(date.closest('form')?.checkValidity()).toBe(false)
  fireEvent.change(date, { target: { value: '2099-06-10T20:00' } })
  expect(date.closest('form')?.checkValidity()).toBe(true)
})

it('leaves out a match that started before saving, and keeps the other edits', async () => {
  await open()
  const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } })
  await screen.findByText('Brak zmian')
  type('Kurs X, Polska – Dania', '3')
  type('Kurs X, Niemcy – Dania', '4')
  api.put.mockRejectedValueOnce('Mecz już się rozpoczął.')
  const { not_finished } = (await api.get('/matches')) as { not_finished: ReturnType<typeof api.match>[] }
  api.get.mockResolvedValueOnce({ not_finished: not_finished.filter(({ id }) => id !== 1), finished: [] })
  fireEvent.click(screen.getByText('Zapisz 2 mecze'))
  // Nothing typed now could be saved.
  expect(screen.getByLabelText('Kurs X, Niemcy – Dania').matches(':disabled')).toBe(true)
  fireEvent.click(await screen.findByText('Zapisz 1 mecz'))
  await waitFor(() => expect(api.put).toHaveBeenLastCalledWith(expect.anything(), { matches: [{ id: 2, tie: 4 }] }))
})

it('sends only what was changed, and not matches that have started', async () => {
  await open()
  await screen.findByText('Brak zmian')
  expect(screen.queryByLabelText('Drużyna 1, Trwa – Dania')).toBeNull()
  const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } })
  type('Kurs 1, Polska – Dania', '')
  type('Drużyna 1, Niemcy – Dania', 'Włochy')
  type('Kurs X, Niemcy – Dania', '3.2')
  type('Kurs 1, Niemcy – Dania', '9')
  type('Kurs 1, Niemcy – Dania', '1.5')
  fireEvent.click(screen.getByText('Zapisz 2 mecze'))
  await waitFor(() =>
    expect(api.put).toHaveBeenCalledWith('/matches/batch?pool=1', {
      matches: [{ id: 1, win_a: null }, { id: 2, team_a: 'Włochy', tie: 3.2 }],
    }),
  )
  await screen.findByText(/Zapisano: 2 mecze/)
})
