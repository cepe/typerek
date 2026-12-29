// Colour of the round position badge. Gold / silver / bronze for the podium, a
// softer amber for the rest of the prize zone (positions 4..N), plain otherwise.
export function positionBadgeClass(position: number, rewarded: number): string {
  // Medals use slightly deeper, less saturated shades in dark mode so they don't
  // glare on the dark page. Silver keeps fixed-dark text (text-ink would flip to
  // near-white in dark mode and vanish on the light-grey chip).
  if (position === 1) return 'bg-yellow-400 text-white dark:bg-yellow-500 dark:text-yellow-950'
  if (position === 2) return 'bg-gray-300 text-gray-900 dark:bg-slate-400 dark:text-slate-950'
  if (position === 3) return 'bg-amber-600 text-white dark:bg-amber-700'
  if (position <= rewarded) {
    return 'bg-highlight text-highlight-fg ring-1 ring-highlight-fg/30'
  }
  return 'bg-surface text-muted'
}
