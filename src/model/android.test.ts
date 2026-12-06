import { describe, expect, it } from 'vitest'
import { swipeDirection } from './android'

describe('Android row gestures', () => {
  it('accepts horizontal swipes and rejects taps, diagonal scrolls and slow drags', () => {
    expect(swipeDirection(-85, 14, 260)).toBe('left')
    expect(swipeDirection(70, -5, 160)).toBe('right')
    expect(swipeDirection(30, 0, 100)).toBeUndefined()
    expect(swipeDirection(85, 64, 100)).toBeUndefined()
    expect(swipeDirection(110, 5, 1000)).toBeUndefined()
  })
})
