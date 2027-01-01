import { useState } from 'react'
import { apiErrorMessage } from '@/api/client'
import type { InvitationCreated } from '@/api/types'

// The link and the error shown at the top of a page with a list of users.
export function useAccountLink() {
  const [created, setCreated] = useState<InvitationCreated | null>(null)
  const [error, setError] = useState<string | null>(null)

  // The list is long, so the message at the top may be out of sight.
  const showError = (err: unknown) => {
    setError(apiErrorMessage(err))
    window.scrollTo({ top: 0, behavior: 'smooth' })
  }

  // Resolves to whether there is a link now.
  const showLink = async (request: Promise<InvitationCreated>) => {
    setError(null)
    try {
      setCreated(await request)
      return true
    } catch (err) {
      showError(err)
      return false
    }
  }

  return { created, error, showLink, showError, clearError: () => setError(null) }
}
