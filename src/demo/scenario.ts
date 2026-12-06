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

export function setProxy(records: DnsRecord[], id: string): DnsRecord[] {
  return records.map(record => record.id === id && record.proxiable
    ? { ...record, proxied: !record.proxied, ttl: record.proxied ? record.ttl : 1 }
    : record)
}

export function localAlias(domain: string, prefix: string, random = Math.random): string {
  const cleaned = prefix.toLowerCase().replace(/[^a-z0-9-]/g, '').replace(/^-+|-+$/g, '').slice(0, 24) || 'alias'
  const suffix = Math.floor(random() * 36 ** 5).toString(36).padStart(5, '0')
  return `${cleaned}.${suffix}@${domain}`
}

export type DemoState = {
  records: DnsRecord[]
  aliases: string[]
  objects: { name: string; bytes: number }[]
  approved: boolean
}

export function freshDemo(): DemoState {
  return {
    records: exampleRecords.map(record => ({ ...record })),
    aliases: [],
    objects: [{ name: 'wallpaper.webp', bytes: 842122 }, { name: 'release-notes.txt', bytes: 4341 }],
    approved: false,
  }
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
