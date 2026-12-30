import { describe, expect, it } from 'vitest'
import type { Pool } from '@/api/types'
import { defaultPool, poolScope, poolTitle } from './pool'

describe('poolScope', () => {
  it('names the pool in links, requests and query keys', () => {
    const { path, api, key } = poolScope('7')
    expect(path('/matches/3')).toBe('/pools/7/matches/3')
    expect(api('/ranking')).toBe('/ranking?pool=7')
    expect(key(['ranking'])).toEqual(['ranking', { pool: '7' }])
  })
})

describe('defaultPool', () => {
  const pool = (id: number, tournament: string, joined: boolean) => ({ id, tournament, joined }) as Pool

  it('is the newest one, even if the viewer only played earlier', () => {
    expect(defaultPool([pool(2, 'Euro 2028', false), pool(1, 'Euro 2024', true)])?.id).toBe(2)
    expect(defaultPool([])).toBeUndefined()
  })

  it('prefers the pool of that tournament which the viewer has joined', () => {
    expect(defaultPool([pool(2, 'Euro 2028', false), pool(1, 'Euro 2028', true)])?.id).toBe(1)
  })
})

describe('poolTitle', () => {
  it('names the pool only when it has a name', () => {
    expect(poolTitle({ id: 1, tournament: 'Euro 2024', name: null })).toBe('Euro 2024')
    expect(poolTitle({ id: 2, tournament: 'Euro 2024', name: 'friends' })).toBe('Euro 2024 · friends')
  })
})
