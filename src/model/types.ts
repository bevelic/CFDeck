export type Page = 'overview' | 'domains' | 'network' | 'tools' | 'ai' | 'settings'
export type Mode = 'demo' | 'live'
export type RecordType = 'A' | 'AAAA' | 'CNAME' | 'TXT' | 'MX' | 'CAA' | 'SRV' | 'HTTPS' | 'SVCB'
export type DnsRecord = {
  id: string
  type: RecordType
  name: string
  content: string
  ttl: number
  proxied: boolean
  proxiable: boolean
  priority?: number
}
export type Zone = { id: string; name: string; status: string }
export type Measurement = {
  value: number | null
  unit: string
  source: string
  observedAt: string
  window: string
  completeness: 'complete' | 'partial' | 'unknown'
}
export type RemoteError = { kind: string; message: string; status?: number }
export type Profile = { id: string; name: string; accountId: string }
