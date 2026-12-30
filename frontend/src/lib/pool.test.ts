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

const pool = (id: number, tournament: string, state?: 'joined' | 'invited') =>
  ({ id, tournament, joined: state === 'joined', invited: state === 'invited' }) as Pool

describe('poolsOfViewer', () => {
  it('has those the viewer plays in or is invited to', () => {
    const pools = [pool(3, 'Euro 2028', 'invited'), pool(2, 'World Cup 2026'), pool(1, 'Euro 2024', 'joined')]
    expect(poolsOfViewer(pools).map(({ id }) => id)).toEqual([3, 1])
  })
})

describe('defaultPool', () => {
  it('is the newest pool of the viewer', () => {
    expect(defaultPool([pool(2, 'Euro 2028', 'invited'), pool(1, 'Euro 2024', 'joined')])?.id).toBe(2)
    expect(defaultPool([pool(2, 'Euro 2028'), pool(1, 'Euro 2024', 'joined')])?.id).toBe(1)
  })

  it('stays with the league the viewer plays in when they are invited to another one', () => {
    expect(defaultPool([pool(2, 'Euro 2028', 'invited'), pool(1, 'Euro 2028', 'joined')])?.id).toBe(1)
  })

  it('is the newest of all when none concerns the viewer', () => {
    expect(defaultPool([pool(2, 'Euro 2028'), pool(1, 'Euro 2024')])?.id).toBe(2)
    expect(defaultPool([])).toBeUndefined()
  })
})

describe('poolTitle', () => {
  it('names the pool only when it has a name', () => {
    expect(poolTitle({ id: 1, tournament: 'Euro 2024', name: null })).toBe('Euro 2024')
    expect(poolTitle({ id: 2, tournament: 'Euro 2024', name: 'friends' })).toBe('Euro 2024 · friends')
  })
})
