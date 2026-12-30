// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { afterEach, expect, it, vi } from 'vitest'
import type { MatchDetail } from '@/api/types'
import MatchForm from './MatchForm'

vi.mock('@/api/client', () => ({ default: { get: async () => [] } }))

afterEach(cleanup)

const started = { id: 1, team_a: 'A', team_b: 'B', start: '2028-06-09T19:00:00Z', started: true, odds: {} }
const form = (result_a: number | null, result_b: number | null, onSave: () => Promise<void>) => (
  <QueryClientProvider client={new QueryClient()}>
    <MemoryRouter>
      <MatchForm match={{ ...started, result_a, result_b } as MatchDetail} onSave={onSave} />
    </MemoryRouter>
  </QueryClientProvider>
)

it('leaves the result alone unless it was edited, even if someone else has entered one', async () => {
  const onSave = vi.fn(async () => {})
  const { rerender } = render(form(null, null, onSave))
  rerender(form(1, 0, onSave))
  fireEvent.change(screen.getAllByLabelText('Drużyna 1')[0], { target: { value: 'C' } })
  fireEvent.click(screen.getByText('Zapisz'))
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ team_a: 'C', team_b: 'B' }))
})

it('sends both results when one of them was edited', async () => {
  const onSave = vi.fn(async () => {})
  render(form(1, 0, onSave))
  fireEvent.change(screen.getAllByLabelText('Drużyna 2')[1], { target: { value: '2' } })
  fireEvent.click(screen.getByText('Zapisz'))
  await waitFor(() => expect(onSave).toHaveBeenCalledWith({ team_a: 'A', team_b: 'B', result_a: 1, result_b: 2 }))
})
