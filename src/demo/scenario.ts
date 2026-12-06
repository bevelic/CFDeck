import type { DnsRow } from '../model/dns'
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
  objects: { name: string; bytes: number }[]
  approved: boolean
}

export function freshDemo(): DemoState {
  return {
    records: exampleRecords.map(record => ({ ...record })),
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
