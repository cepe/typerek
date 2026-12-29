import { Link, type LinkProps } from 'react-router-dom'
import { usePoolScope } from '@/lib/pool'

// A link to another page that stays within the pool in scope.
export default function PoolLink({ to, ...props }: Omit<LinkProps, 'to'> & { to: string }) {
  const { path } = usePoolScope()
  return <Link to={path(to)} {...props} />
}
