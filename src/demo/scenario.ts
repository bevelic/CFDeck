import type { DnsRow } from '../model/dns'
import { servingOrigin, type ObjectEntry, type R2Domain, type R2DomainChange } from '../model/storage'
import type { DnsRecord, Zone } from '../model/types'

export const zones: Zone[] = [
  { id: 'harbor', name: 'harbor.example', status: 'active' },
  { id: 'static', name: 'pinhole.example', status: 'active' },
]

export const exampleRecords: DnsRecord[] = [
  { id: 'dns-1', type: 'A', name: 'harbor.example', content: '192.0.2.20', ttl: 1, proxied: true, proxiable: true },
  { id: 'dns-2', type: 'CNAME', name: 'www.harbor.example', content: 'harbor.example', ttl: 1, proxied: true, proxiable: true },
  { id: 'dns-3', type: 'TXT', name: 'harbor.example', content: 'v=spf1 -all', ttl: 3600, proxied: false, proxiable: false },
  { id: 'dns-4', type: 'AAAA', name: 'api.harbor.example', content: '2001:db8::27', ttl: 300, proxied: false, proxiable: true },
  { id: 'dns-5', type: 'MX', name: 'pinhole.example', content: 'mail.pinhole.example', ttl: 3600, proxied: false, proxiable: false, priority: 10 },
]

export type DemoState = {
  records: DnsRow[]
  objects: ObjectEntry[]
  r2Domains: R2Domain[]
  approved: boolean
}

export function freshDemo(): DemoState {
  return {
    records: exampleRecords.map(record => ({ ...record })),
    objects: [{ key: 'wallpaper.webp', size: 842122 }, { key: 'docs/release-notes.txt', size: 4341 }],
    r2Domains: [{ domain:'cdn.harbor.example', enabled:true, status:{ownership:'active',ssl:'active'} }],
    approved: false,
  }
}

export function demoR2Folder(entries: ObjectEntry[], prefix: string) {
  const folders = new Set<string>()
  const objects: ObjectEntry[] = []
  for (const entry of entries) {
    if (!entry.key.startsWith(prefix)) continue
    const slash = entry.key.indexOf('/',prefix.length)
    if (slash >= 0) folders.add(entry.key.slice(0,slash + 1))
    else objects.push(entry)
  }
  return {folders:[...folders].sort(), objects}
}

export function demoR2Domain(domains: R2Domain[], change: R2DomainChange) {
  const current = domains.find(item => item.domain === change.domain)
  if (change.operation === 'access' || change.operation === 'detach') {
    if (!current || current.enabled !== change.previous) throw new Error('The resource changed or already exists.')
    if (change.operation === 'detach') return domains.filter(item => item.domain !== change.domain)
    return domains.map(item => item.domain === change.domain ? {...item,enabled:change.enabled} : item)
  }
  if (current) throw new Error('The resource changed or already exists.')
  const next = { domain:change.domain, enabled:true, status:{ownership:'active',ssl:'active'} }
  if (!servingOrigin(next)) throw new Error('Enter a valid hostname without a scheme, port or path.')
  const zone = zones.find(item => item.id === change.zone)
  if (!zone || (change.domain !== zone.name && !change.domain.endsWith('.' + zone.name))) throw new Error('Use the selected zone or a subdomain of it.')
  return [...domains,next]
}

export function fuzzy(input: string, value: string): boolean {
  const target = value.toLowerCase()
  let cursor = -1
  for (const letter of input.trim().toLowerCase()) {
    cursor = target.indexOf(letter, cursor + 1)
    if (cursor < 0) return false
  }
  return true
}

// 单词和前缀优先于子序列，避免搜索 AI 时先选中 Domains。
export function commandRank(input: string, title: string): number {
  const query = input.trim().toLowerCase()
  const label = title.toLowerCase()
  if (!query || label === query) return 0
  const words = label.split(/[^\p{L}\p{N}]+/u)
  if (words.includes(query)) return 1
  if (label.startsWith(query)) return 2
  if (label.includes(query)) return 3
  return fuzzy(query, label) ? 4 : 5
}
