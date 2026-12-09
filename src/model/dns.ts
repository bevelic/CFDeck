import type { CloudflareProduct } from './live'
import { invoke } from '@tauri-apps/api/core'
import type { RecordType, Zone } from './types'

export const recordTypes = ['A', 'AAAA', 'CNAME', 'TXT', 'MX', 'CAA', 'SRV', 'HTTPS', 'SVCB'] as const
export const isEditable = (value: string): value is RecordType => recordTypes.some(type => type === value)
export const canProxy = (type: string) => type === 'A' || type === 'AAAA' || type === 'CNAME'

export type DnsData = {flags:number;tag:string;value:string} | {priority:number;weight:number;port:number;target:string} | {priority:number;target:string;value:string}
export type DnsFilter = {search?:string;type?:string;proxied?:boolean}
export const isStructured = (type:string) => type === 'CAA' || type === 'SRV' || type === 'HTTPS' || type === 'SVCB'

export type DnsInput = {
  type: RecordType
  name: string
  content: string
  ttl: number
  data?: DnsData
  comment?: string
  tags?: string[]
  priority?: number
  proxied?: boolean
}

export type DnsRow = {
  id: string
  type: string
  name: string
  content?: string | null
  ttl: number
  data?: Record<string,unknown> | null
  comment?: string | null
  tags?: string[] | null
  proxied?: boolean | null
  proxiable?: boolean | null
  priority?: number | null
  modifiedOn?: string | null
}

export type DnsChange =
  | { operation: 'create'; record: DnsInput }
  | { operation: 'edit'; id: string; revision: string; record: DnsInput }
  | { operation: 'proxy'; id: string; revision: string; enabled: boolean }
  | { operation: 'delete'; id: string; revision: string }

export type ListPage<T> = { items: T[]; totalPages: number | null }
export type DnsSearchResult = {
  groups: { zone: Zone; records: ListPage<DnsRow> }[]
  zonesSearched: number
  failedZones: number
  zoneListIncomplete: boolean
}
export type DnsBatchChange = 'remove' | 'enableProxy' | 'disableProxy'
export type DnsBatchTarget = {id:string;revision:string}
export type DnsBatchResult = {id:string;confirmed:boolean}
export type DnsImportPreview = {zone:string;fingerprint:string|null;records:{name:string;kind:string;ttl:number;content:string;blocked:string|null}[]}
export type DnsImportResult = {recsAdded:number;totalRecordsParsed:number}

export function recordOwnerName(input: string, zoneName: string) {
  const zone = zoneName.toLowerCase()
  const value = input.trim().toLowerCase()
  const name = value.replace(/\.$/, '')
  const owner = value === '@' ? zone : name === zone || name.endsWith('.' + zone)
    ? name : value.includes('.') ? '' : `${name}.${zone}`
  if (owner.length <= 253 && owner.split('.').every((label, index) =>
    (index === 0 && label === '*') || /^[a-z0-9_](?:[a-z0-9_-]{0,61}[a-z0-9_])?$/.test(label))) return owner
}

export function demoChange(rows: DnsRow[], zone: Zone, change: DnsChange) {
  if (change.operation === 'proxy') return rows.map(row => row.id === change.id && row.proxiable
    ? { ...row, proxied: change.enabled, ttl: change.enabled ? 1 : row.ttl } : row)
  if (change.operation === 'delete') return rows.filter(row => row.id !== change.id)
  const input = change.record
  const resolved = recordOwnerName(input.name, zone.name)
  if (!resolved) throw new Error('Enter @, a short hostname such as test, or a full name in this zone.')
  const id = change.operation === 'create' ? globalThis.crypto.randomUUID() : change.id
  const row = { id, ...input, name: resolved, ttl: input.proxied ? 1 : input.ttl, proxiable: canProxy(input.type) }
  return change.operation === 'create' ? [...rows, row] : rows.map(old => old.id === id ? row : old)
}

export const dnsApi = {
  zones: (id: string, page: number, product?: CloudflareProduct) => invoke<ListPage<Zone>>('cf_zones', { id, page, product }),
  record: (id: string, zone: string, record: string) => invoke<DnsRow>('cf_record', {id, zone, record}),
  records: (id: string, zone: string, page: number, filter?:DnsFilter) => invoke<ListPage<DnsRow>>('cf_dns', { id, zone, page, filter }),
  search: (id: string, filter: DnsFilter) => invoke<DnsSearchResult>('cf_dns_search', { id, filter }),
  change: (id: string, zone: string, change: DnsChange) => invoke<DnsRow | null>('cf_dns_change', { id, zone, change }),
  exportZone: (id:string,zone:string) => invoke<boolean>('cf_dns_export',{id,zone}),
  batch: (id:string,zone:string,targets:DnsBatchTarget[],change:DnsBatchChange) => invoke<DnsBatchResult[]>('cf_dns_batch',{id,zone,targets,change}),
  previewImport: (id:string,zone:string,text:string) => invoke<DnsImportPreview>('cf_dns_import_preview',{id,zone,text}),
  applyImport: (id:string,zone:string,text:string,fingerprint:string) => invoke<DnsImportResult>('cf_dns_import',{id,zone,text,fingerprint}),
}

export type DomainHit = {
  profileId: string; profileName: string; zone: Zone
  recordId: string | null; name: string; recordType: string | null
}
export type DomainTarget = DomainHit & { sequence: number }
export type TunnelHit = {profileId:string;profileName:string;tunnelId:string;tunnelName:string;hostname:string|null}
export type TunnelTarget = TunnelHit & {sequence:number}
export type DomainSearchResult = {
  hits: DomainHit[]; tunnelHits:TunnelHit[]; tunnelProfiles:number; tunnelIngress:number; profiles: number; recordZones: number; partial: boolean; failed: number
}
export const searchDomains = (query: string, includeRecords: boolean, includeTunnels:boolean) =>
  invoke<DomainSearchResult>('cf_domain_search', {query, includeRecords, includeTunnels})
