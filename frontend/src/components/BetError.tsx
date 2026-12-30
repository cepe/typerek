import type { usePlaceBet } from '@/api/hooks'
import { apiErrorMessage } from '@/api/client'

// Tells that the bet the viewer has just placed was not saved.
export default function BetError({ placeBet }: { placeBet: ReturnType<typeof usePlaceBet> }) {
  if (!placeBet.isError) return null
  return (
    <p role="alert" className="mt-2 text-sm font-medium text-danger">
      Typ niezapisany. {apiErrorMessage(placeBet.error, 'Sprawdź połączenie i spróbuj ponownie.')}
    </p>
  )
}
