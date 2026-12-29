import { describe, expect, it } from 'vitest'
import { poolScope, poolTitle } from './pool'

describe('poolScope', () => {
  it('names the newest pool in requests but not in links', () => {
    const { path, api, key } = poolScope('', '7')
    expect(path('/matches/3')).toBe('/matches/3')
    expect(api('/ranking')).toBe('/ranking?pool=7')
    expect(key(['ranking'])).toEqual(['ranking', { pool: '7' }])
  })

  it('keeps links within a chosen pool', () => {
    expect(poolScope('/pools/7', '7').path('/matches/3')).toBe('/pools/7/matches/3')
  })
})

describe('poolTitle', () => {
  it('names the pool only when it has a name', () => {
    expect(poolTitle({ id: 1, tournament: 'Euro 2024', name: null })).toBe('Euro 2024')
    expect(poolTitle({ id: 2, tournament: 'Euro 2024', name: 'friends' })).toBe('Euro 2024 · friends')
  })
})
