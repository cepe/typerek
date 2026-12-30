import { useEffect, useRef, useState, type FormEvent } from 'react'
import { apiErrorMessage } from '@/api/client'
import { useSavePool } from '@/api/hooks'
import type { Pool } from '@/api/types'
import Alert from '@/components/Alert'

// Adds a tournament, or edits the given one. Admins only.
export default function PoolForm({ pool, onDone }: { pool?: Pool; onDone: () => void }) {
  const form = useRef<HTMLFormElement>(null)
  const save = useSavePool(pool?.id)
  const [tournament, setTournament] = useState(pool?.tournament ?? '')
  const [name, setName] = useState(pool?.name ?? '')
  const [rewarded, setRewarded] = useState(String(pool?.rewarded_positions ?? 5))

  // The button that opens the form may be far below it.
  useEffect(() => {
    // Not returned: newer browsers give a promise, which React would call as a cleanup.
    form.current?.scrollIntoView({ block: 'nearest' })
  }, [])

  const onSubmit = (event: FormEvent) => {
    event.preventDefault()
    save.mutate(
      { tournament, name: name.trim() || null, rewarded_positions: Number(rewarded) },
      { onSuccess: onDone },
    )
  }

  return (
    <form ref={form} onSubmit={onSubmit} className="card card-body mb-5 space-y-4">
      {save.isError && (
        <Alert kind="alert" onClose={() => save.reset()}>
          {apiErrorMessage(save.error)}
        </Alert>
      )}
      <div className="grid gap-4 sm:grid-cols-3">
        <div>
          <label className="label" htmlFor="tournament">Turniej</label>
          <input
            id="tournament"
            className="field"
            placeholder="np. Euro 2028"
            required
            value={tournament}
            onChange={(e) => setTournament(e.target.value)}
          />
        </div>
        <div>
          <label className="label" htmlFor="pool-name">Nazwa ligi (gdy jest kilka)</label>
          <input id="pool-name" className="field" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div>
          <label className="label" htmlFor="rewarded">Nagradzane miejsca</label>
          <input
            id="rewarded"
            type="number"
            min="0"
            step="1"
            className="field"
            required
            value={rewarded}
            onChange={(e) => setRewarded(e.target.value)}
          />
        </div>
      </div>
      <div className="flex justify-end gap-2">
        <button type="button" className="btn btn-ghost" onClick={onDone}>Anuluj</button>
        <button type="submit" className="btn btn-brand" disabled={save.isPending}>
          {save.isPending ? 'Zapisuję…' : 'Zapisz'}
        </button>
      </div>
    </form>
  )
}
