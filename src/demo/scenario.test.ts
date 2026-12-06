import { describe, expect, it } from 'vitest'
import { demoChange } from '../model/dns'
import { freshDemo, fuzzy, localAlias, zones } from './scenario'

describe('demo isolation', () => {
  it('resets a mutated record and does not proxy TXT records', () => {
    const demo = freshDemo()
    const proxied = demoChange(demo.records, zones[0], { operation: 'proxy', id: 'dns-1', revision: '', enabled: false })
    const changed = demoChange(proxied, zones[0], { operation: 'proxy', id: 'dns-3', revision: '', enabled: true })
    expect(changed.find(row => row.id === 'dns-1')?.proxied).toBe(false)
    expect(changed.find(row => row.id === 'dns-3')?.proxied).toBe(false)
    expect(freshDemo().records[0].proxied).toBe(true)
  })
  it('creates, edits and removes an isolated MX record without changing the fixture', () => {
    const demo = freshDemo()
    const mx = { type: 'MX', name: '@', ttl: 3600, priority: 10, content: 'mail.harbor.example' } as const
    const added = demoChange(demo.records, zones[0], { operation: 'create', record: mx })
    const created = added.find(row => !demo.records.some(old => old.id === row.id))!
    expect(created).toMatchObject({ name: 'harbor.example', priority: 10, proxiable: false })
    const edited = demoChange(added, zones[0], { operation: 'edit', id: created.id, revision: '', record: {...mx, priority: 30} })
    expect(edited.find(row => row.id === created.id)?.priority).toBe(30)
    expect(demoChange(edited, zones[0], { operation: 'delete', id: created.id, revision: '' })).toEqual(demo.records)
    expect(() => demoChange(demo.records, zones[0], { operation: 'create', record: {...mx, name: 'elsewhere.test'} })).toThrow()
  })

  it('normalizes a user label for a local demo alias', () => {
    expect(localAlias('harbor.example', ' Shop! ', () => 0)).toBe('shop.00000@harbor.example')
  })
  it('matches a compact query without treating regex punctuation as syntax', () => {
    expect(fuzzy('hrbr', 'harbor.example')).toBe(true)
    expect(fuzzy('[', 'harbor.example')).toBe(false)
  })
})
