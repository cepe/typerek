import type { User } from '@/api/types'

// Whether the account can be used to sign in.
export default function StatusBadge({ user }: { user: User }) {
  return user.active ? (
    <span className="badge badge-success">Aktywny</span>
  ) : (
    <span className="badge badge-warning">Bez hasła</span>
  )
}
