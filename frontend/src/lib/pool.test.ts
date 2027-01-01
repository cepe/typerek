import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Pool } from '@/api/types'
import { defaultPool, initialPool, poolScope, poolTitle, rememberPool } from './pool'

describe('poolScope', () => {
  it('names the pool in links, requests and query keys', () => {
    const { path, api, key } = poolScope('7')
    expect(path('/matches/3')).toBe('/pools/7/matches/3')
    expect(api('/ranking')).toBe('/ranking?pool=7')
    expect(key(['ranking'])).toEqual(['ranking', { pool: '7' }])
  })
})

const pool = (id: number, joined = false) => ({ id, joined }) as Pool

describe('defaultPool', () => {
  it('is the newest pool the viewer plays in, or else the newest of all', () => {
    expect(defaultPool([pool(3), pool(2, true), pool(1, true)])?.id).toBe(2)
    expect(defaultPool([pool(2), pool(1)])?.id).toBe(2)
    expect(defaultPool([])).toBeUndefined()
  })
})

describe('initialPool', () => {
  const stored = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => stored.set(key, value),
  })
  afterEach(() => stored.clear())
  const pools = [pool(2, true), pool(1, true)]
  const withNext = [pool(3, true), ...pools]

  it('is the one opened last, as long as the viewer can see it', () => {
    expect(initialPool(pools)?.id).toBe(2)
    rememberPool(pools, 1)
    expect(initialPool(pools)?.id).toBe(1)
    expect(initialPool([pool(2, true)])?.id).toBe(2)
  })

  it('gives way to a newer tournament, unless the viewer chooses the old one again', () => {
    rememberPool(pools, 2)
    // A page of the old one is still open.
    rememberPool(withNext, 2)
    expect(initialPool(withNext)?.id).toBe(3)
    rememberPool(withNext, 2, true)
    expect(initialPool(withNext)?.id).toBe(2)
  })
})

describe('poolTitle', () => {
  it('names the pool only when it has a name', () => {
    expect(poolTitle({ id: 1, tournament: 'Euro 2024', name: null })).toBe('Euro 2024')
    expect(poolTitle({ id: 2, tournament: 'Euro 2024', name: 'friends' })).toBe('Euro 2024 · friends')
  })
})
