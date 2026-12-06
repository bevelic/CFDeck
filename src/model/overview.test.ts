import { describe, expect, it } from 'vitest'
import { boundedPages, nextRegistration, onlineCounts } from './overview'

describe('overview projections', () => {
  it('distinguishes no devices, unreported state and offline devices', () => {
    expect(onlineCounts([])).toEqual({ total: 0, online: 0, unknown: 0 })
    expect(onlineCounts([null])).toEqual({ total: 1, online: null, unknown: 1 })
    expect(onlineCounts([true, false, null])).toEqual({ total: 3, online: 1, unknown: 1 })
  })

  it('ignores dates for pending registrations and keeps an expired domain visible', () => {
    expect(nextRegistration([
      { domainName: 'registration.example', expiresAt: '2026-12-01T00:00:00Z', status: 'pending' },
      { domainName: 'expired.example', expiresAt: '2026-12-05T00:00:00Z', status: 'expired' },
      { domainName: 'later.example', expiresAt: '2026-12-15T00:00:00Z', status: 'active' },
    ], Date.parse('2026-12-06T00:00:00Z'))?.domain).toBe('expired.example')
  })

  it('bounds discovery and marks a list incomplete when another page exists', async () => {
    const calls: number[] = []
    const result = await boundedPages(async page => { calls.push(page); return { items: [page], totalPages: 3 } }, 1, 2)
    expect(calls).toEqual([1, 2])
    expect(result).toEqual({ items: [1, 2], partial: true })
  })
})
