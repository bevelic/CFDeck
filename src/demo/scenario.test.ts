import { describe, expect, it } from 'vitest'
import { freshDemo, fuzzy, localAlias, setProxy } from './scenario'

describe('demo isolation', () => {
  it('resets a mutated record and does not proxy TXT records', () => {
    const demo = freshDemo()
    const changed = setProxy(setProxy(demo.records, 'dns-1'), 'dns-3')
    expect(changed.find(row => row.id === 'dns-1')?.proxied).toBe(false)
    expect(changed.find(row => row.id === 'dns-3')?.proxied).toBe(false)
    expect(freshDemo().records[0].proxied).toBe(true)
  })
  it('normalizes a user label for a local demo alias', () => {
    expect(localAlias('harbor.example', ' Shop! ', () => 0)).toBe('shop.00000@harbor.example')
  })
  it('matches a compact query without treating regex punctuation as syntax', () => {
    expect(fuzzy('hrbr', 'harbor.example')).toBe(true)
    expect(fuzzy('[', 'harbor.example')).toBe(false)
  })
})
