// Medal colours for the podium. Slightly deeper, less saturated shades in dark mode
// so they don't glare; silver keeps fixed-dark text to stay readable on light grey.
const MEDALS: Record<number, string> = {
  1: 'bg-yellow-400 text-white dark:bg-yellow-500 dark:text-yellow-950',
  2: 'bg-gray-300 text-gray-900 dark:bg-slate-400 dark:text-slate-950',
  3: 'bg-amber-600 text-white dark:bg-amber-700',
}

export default function RankBadge({ position }: { position: number }) {
  return (
    <span
      className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-xs font-bold tabular-nums ${
        MEDALS[position] ?? 'bg-surface text-muted'
      }`}
    >
      {position}
    </span>
  )
}
