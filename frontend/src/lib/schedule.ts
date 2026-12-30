import type { BetType } from '@/api/types'
import { BET_TYPES } from '@/lib/bets'
import { flagCode } from '@/lib/flags'

// Stands for a team that is not known yet. The server knows it too.
export const UNKNOWN_TEAM = '?'

export type NewMatch = { start: string; team_a: string; team_b: string } & Partial<Record<BetType, number>>

export interface ScheduleProblem {
  // Counted from 1.
  line: number
  message: string
}

const TIME_ZONE = 'Europe/Warsaw'
const clock = new Intl.DateTimeFormat('en-GB', {
  timeZone: TIME_ZONE,
  year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23',
})

// What clocks in Poland show at the given moment, as if it were UTC.
function polishClock(time: number): number {
  const part = Object.fromEntries(clock.formatToParts(time).map(({ type, value }) => [type, Number(value)]))
  return Date.UTC(part.year, part.month - 1, part.day, part.hour, part.minute)
}

// Whether the viewer's clock agrees with the one in Poland at the given moment.
export function isPolishTime(iso: string): boolean {
  const date = new Date(iso)
  const local = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate(), date.getHours(), date.getMinutes())
  return polishClock(date.getTime()) === local
}

// The moment when clocks in Poland show "2028-06-09 21:00", wherever the viewer is; null when
// there is no such time.
export function parsePolishTime(text: string): string | null {
  const match = /^(\d{4})-(\d\d)-(\d\d)[ T](\d\d):(\d\d)$/.exec(text)
  if (!match) return null
  const [year, month, day, hour, minute] = match.slice(1).map(Number)
  const wanted = Date.UTC(year, month - 1, day, hour, minute)
  // Poland is one or two hours ahead of UTC.
  const time = [2, 1].map((hours) => wanted - hours * 3_600_000).find((guess) => polishClock(guess) === wanted)
  // Date.UTC accepts even February 31.
  const isDate = new Date(wanted).toISOString().startsWith(text.replace(' ', 'T'))
  return time !== undefined && isDate ? new Date(time).toISOString() : null
}

function parseLine(text: string): NewMatch | string {
  const [when, teamA = '', teamB = '', ...odds] = text.split(/[;\t]/).map((field) => field.trim())
  const start = parsePolishTime(when)
  if (!start) return `zła data „${when}”, powinna być np. 2028-06-09 21:00`
  if (!teamA || !teamB) return 'brakuje drużyny'
  if (teamA === teamB && teamA !== UNKNOWN_TEAM) return 'dwa razy ta sama drużyna'
  while (odds[odds.length - 1] === '') odds.pop()
  if (odds.length > BET_TYPES.length) return `za dużo kursów (najwyżej ${BET_TYPES.length})`
  const match: NewMatch = { start, team_a: teamA, team_b: teamB }
  for (const [index, value] of odds.entries()) {
    if (value === '') continue
    if (!/^\d+([.,]\d+)?$/.test(value)) return `zły kurs „${value}”`
    match[BET_TYPES[index][0]] = Number(value.replace(',', '.'))
  }
  return match
}

// Reads a schedule with a match in each line: the start in Polish time, both teams and
// optionally the odds, separated by semicolons or, as pasted from a spreadsheet, tabs. Empty
// lines and those that start with # are left out.
export function parseSchedule(text: string): { matches: NewMatch[]; problems: ScheduleProblem[] } {
  const matches: NewMatch[] = []
  const problems: ScheduleProblem[] = []
  const seen = new Map<string, number>()
  for (const [index, row] of text.split(/\r?\n/).entries()) {
    const line = index + 1
    if (!row.trim() || row.trim().startsWith('#')) continue
    const match = parseLine(row)
    if (typeof match === 'string') {
      problems.push({ line, message: match })
      continue
    }
    const key = [match.start, ...[match.team_a, match.team_b].sort()].join(';')
    const known = match.team_a !== UNKNOWN_TEAM || match.team_b !== UNKNOWN_TEAM
    if (known && seen.has(key)) {
      problems.push({ line, message: `ten sam mecz co w linii ${seen.get(key)}` })
      continue
    }
    seen.set(key, line)
    matches.push(match)
  }
  return { matches, problems }
}

// Teams without a flag, most likely misspelled.
export function teamsWithoutFlag(matches: NewMatch[]): string[] {
  const teams = new Set(matches.flatMap(({ team_a, team_b }) => [team_a, team_b]))
  return [...teams].filter((team) => team !== UNKNOWN_TEAM && !flagCode(team))
}
