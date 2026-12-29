import { positionBadgeClass } from '@/lib/positionBadge'

export default function RankBadge({ position }: { position: number }) {
  return (
    <span
      className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-xs font-bold tabular-nums ${positionBadgeClass(
        position,
        0,
      )}`}
    >
      {position}
    </span>
  )
}
