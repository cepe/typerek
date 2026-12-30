import { describe, expect, it } from 'vitest'
import { usesKey } from './usePushSubscription'

const madeWith = (key: number[] | null) =>
  ({ options: { applicationServerKey: key && new Uint8Array(key).buffer } }) as unknown as PushSubscription

describe('usesKey', () => {
  it('compares the bytes of the keys', () => {
    // The URL-safe base64 of 251, 255, 1.
    expect(usesKey(madeWith([251, 255, 1]), '-_8B')).toBe(true)
    expect(usesKey(madeWith([251, 255, 2]), '-_8B')).toBe(false)
    expect(usesKey(madeWith([251, 255]), '-_8B')).toBe(false)
    expect(usesKey(madeWith(null), '-_8B')).toBe(false)
  })
})
