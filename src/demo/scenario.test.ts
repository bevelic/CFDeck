import { describe, expect, it } from 'vitest'
import { demoChange } from '../model/dns'
import { changeDemoMail, demoMailData, newAlias } from '../model/emailRouting'
import { commandRank, demoR2Domain, demoR2Folder, freshDemo, fuzzy, zones } from './scenario'
import { servingOrigin } from '../model/storage'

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

  it('adds a generated alias only to the selected zone and preserves demo Worker routing', () => {
    const alias = newAlias('harbor.example', ' Shop! ')
    expect(alias).toMatch(/^shop\.[a-f0-9]{10}@harbor\.example$/)
    const demo = changeDemoMail({}, 'harbor', {operation:'createAlias',alias,destinationId:'demo-recipient'})
    expect(demo.harbor.rules).toHaveLength(2)
    expect(demo.harbor.rules[0].matchers[0].value).toBe(alias)
    expect(demo.harbor.rules[1].actions[0].type).toBe('worker')
    expect(demoMailData(demo,'static').rules).toEqual({Ok:{items:[],totalPages:1}})
  })
  it('matches a compact query without treating regex punctuation as syntax', () => {
    expect(fuzzy('hrbr', 'harbor.example')).toBe(true)
    expect(fuzzy('[', 'harbor.example')).toBe(false)
  })
  it('gives a real command word priority over a fuzzy domain match', () => {
    expect(commandRank('AI', 'Edge & AI')).toBeLessThan(commandRank('AI', 'Domains'))
    expect(commandRank('AI', '边缘与 AI')).toBeLessThan(commandRank('AI', 'pinhole.example'))
    expect(commandRank('harbor.example', 'harbor.example')).toBeLessThan(commandRank('harbor.example', 'www.harbor.example'))
  })
  it('keeps demo R2 folders isolated and stops generating links when access is disabled', () => {
    const demo = freshDemo()
    expect(demoR2Folder(demo.objects, '').folders).toEqual(['docs/'])
    expect(demoR2Folder(demo.objects, 'docs/').objects.map(item => item.key)).toEqual(['docs/release-notes.txt'])
    expect(() => demoR2Domain(demo.r2Domains, {operation:'attach',zone:'harbor',domain:'other-harbor.example'})).toThrow()
    const disabled = demoR2Domain(demo.r2Domains, {operation:'access',domain:'cdn.harbor.example',previous:true,enabled:false})
    expect(servingOrigin(disabled[0])).toBeUndefined()
    expect(servingOrigin(freshDemo().r2Domains[0])).toBe('https://cdn.harbor.example')
  })
})
