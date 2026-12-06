import { describe, expect, it } from 'vitest'
import { neuronSnapshot, recordNeurons, utcDay } from './workersAi'

describe('Workers AI usage snapshot', () => {
  it('scopes a manually recorded value to one profile and UTC day', () => {
    const entries = new Map<string, string>()
    const storage = { getItem: (key: string) => entries.get(key) ?? null, setItem: (key: string, value: string) => { entries.set(key, value) } }
    const now = utcDay(new Date('2026-12-07T07:00:00+08:00'))
    expect(now).toBe('2026-12-06')
    expect(recordNeurons(storage, 'one', now, 0)).toBe(true)
    expect(neuronSnapshot(storage, 'one', now)).toBe(0)
    expect(neuronSnapshot(storage, 'two', now)).toBeUndefined()
    expect(neuronSnapshot(storage, 'one', '2026-12-07')).toBeUndefined()
    expect(recordNeurons(storage, 'one', now, -1)).toBe(false)
  })
})
