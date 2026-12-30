import { describe, expect, it } from 'vitest'
import { parsePolishTime, parseSchedule, teamsWithoutFlag } from './schedule'

describe('parsePolishTime', () => {
  it('knows summer and winter time', () => {
    expect(parsePolishTime('2028-06-09 21:00')).toBe('2028-06-09T19:00:00.000Z')
    expect(parsePolishTime('2022-11-20 17:00')).toBe('2022-11-20T16:00:00.000Z')
    expect(parsePolishTime('2026-06-14 00:00')).toBe('2026-06-13T22:00:00.000Z')
  })

  it('refuses times that do not exist', () => {
    // The last one is skipped when the clocks go forward.
    for (const text of ['2028-02-31 21:00', '2028-06-09 25:00', '09.06.2028 21:00', '', '2028-03-26 02:30']) {
      expect(parsePolishTime(text)).toBeNull()
    }
  })
})

describe('parseSchedule', () => {
  it('reads matches with and without odds, also from a spreadsheet', () => {
    const { matches, problems } = parseSchedule(
      '# Grupa A\n2028-06-09 21:00; Polska; Niemcy; 2.60; 3,1; 2.90;;\r\n\n2028-06-10 18:00\tWłochy\tDania\t\t3\n2028-07-01 21:00;?;?\n2028-07-01 21:00;?;?',
    )
    expect(problems).toEqual([])
    expect(matches).toEqual([
      { start: '2028-06-09T19:00:00.000Z', team_a: 'Polska', team_b: 'Niemcy', win_a: 2.6, tie: 3.1, win_b: 2.9 },
      { start: '2028-06-10T16:00:00.000Z', team_a: 'Włochy', team_b: 'Dania', tie: 3 },
      { start: '2028-07-01T19:00:00.000Z', team_a: '?', team_b: '?' },
      { start: '2028-07-01T19:00:00.000Z', team_a: '?', team_b: '?' },
    ])
  })

  it('names the lines that are wrong', () => {
    const { problems } = parseSchedule(
      ['jutro; A; B', '2028-06-09 21:00; A', '2028-06-09 21:00; A; A', '2028-06-09 21:00; A; B; x', '2028-06-09 21:00; A; B; 1; 1; 1; 1; 1; 1; 1', '2028-06-09 21:00; A; B', '2028-06-09 21:00; B; A'].join('\n'),
    )
    expect(problems.map(({ line }) => line)).toEqual([1, 2, 3, 4, 5, 7])
    expect(problems[5].message).toBe('ten sam mecz co w linii 6')
  })
})

it('points out teams that may be misspelled', () => {
  const { matches } = parseSchedule('2028-06-09 21:00; Polska; Nimecy\n2028-07-01 21:00;?;Dania')
  expect(teamsWithoutFlag(matches)).toEqual(['Nimecy'])
})
