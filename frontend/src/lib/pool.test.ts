import { describe, expect, it } from 'vitest'
import type { Pool } from '@/api/types'
import { defaultPool, poolScope, poolsOfViewer, poolTitle } from './pool'

describe('poolScope', () => {
  it('names the pool in links, requests and query keys', () => {
    const { path, api, key } = poolScope('7')
    expect(path('/matches/3')).toBe('/pools/7/matches/3')
    expect(api('/ranking')).toBe('/ranking?pool=7')
    expect(key(['ranking'])).toEqual(['ranking', { pool: '7' }])
  })
})

const pool = (id: number, tournament: string, joined: boolean, open: boolean) =>
  ({ id, tournament, joined, open }) as Pool
const ids = (pools: Pool[]) => pools.map(({ id }) => id)

describe('poolsOfViewer', () => {
  it('leaves out tournaments which ended without the viewer', () => {
    const pools = [pool(3, 'Euro 2028', false, true), pool(2, 'World Cup 2026', false, false), pool(1, 'Euro 2024', true, false)]
    expect(ids(poolsOfViewer(pools))).toEqual([3, 1])
  })

  it('leaves out the other leagues of a tournament once the viewer plays in one', () => {
    expect(ids(poolsOfViewer([pool(2, 'Euro 2028', false, true), pool(1, 'Euro 2028', true, true)]))).toEqual([1])
    expect(ids(poolsOfViewer([pool(2, 'Euro 2028', false, true), pool(1, 'Euro 2028', false, true)]))).toEqual([2, 1])
  })
})

describe('defaultPool', () => {
  it('is the newest pool of the viewer', () => {
    expect(defaultPool([pool(2, 'Euro 2028', false, true), pool(1, 'Euro 2024', true, false)])?.id).toBe(2)
    expect(defaultPool([pool(2, 'Euro 2028', false, false), pool(1, 'Euro 2024', true, false)])?.id).toBe(1)
  })

  it('is the newest of all when none concerns the viewer', () => {
    expect(defaultPool([pool(2, 'Euro 2028', false, false), pool(1, 'Euro 2024', false, false)])?.id).toBe(2)
    expect(defaultPool([])).toBeUndefined()
  })
})

describe('poolTitle', () => {
  it('names the pool only when it has a name', () => {
    expect(poolTitle({ id: 1, tournament: 'Euro 2024', name: null })).toBe('Euro 2024')
    expect(poolTitle({ id: 2, tournament: 'Euro 2024', name: 'friends' })).toBe('Euro 2024 · friends')
  })
})
