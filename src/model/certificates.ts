import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'
import type { RemoteError } from './types'

type Observation<T> = { state: 'available'; result: T } | { state: 'unavailable'; result: RemoteError }
export type CertificatePack = { id: string; type: string; status: string; hosts: string[]; certificateAuthority?: string | null; certificates?: {expiresOn:string|null;status:string|null}[]|null }
export type OriginCertificate = { id?: string | null; hostnames?: string[] | null; expiresOn?: string | null; requestType?: string | null }
export const sslModes = ['off','flexible','full','strict'] as const
export type Mode = typeof sslModes[number]
export type Automation = 'auto' | 'custom'
export type ZoneSetting = {value:string;editable?:boolean|null;modifiedOn?:string|null}
export type SslChange =
  | {operation:'encryption';expected:string;modifiedOn:string|null;value:Mode}
  | {operation:'automation';expected:Automation;modifiedOn:string|null;value:Automation}
  | {operation:'universal';expected:boolean;enabled:boolean;replacementChecked:boolean}
export type Ssl = {
  universal: Observation<{ enabled?: boolean | null }>
  mode: Observation<ZoneSetting>
  automation: Observation<ZoneSetting>
  edge: Observation<ListPage<CertificatePack>>
  origin: Observation<ListPage<OriginCertificate>>
}
export type Registration = { domainName: string; expiresAt?: string | null; autoRenew?: boolean | null; locked?:boolean|null;privacyMode?:string|null;createdAt?:string|null;status?: string | null }
export type Registrations = { items: Registration[]; cursor: string | null }

export const certificateApi = {
  ssl: (id: string, zone: string, edgePage: number, originPage: number) => invoke<Ssl>('cf_ssl', {id, zone, edgePage, originPage}),
  sslChange: (id:string,zone:string,confirmedName:string,change:SslChange) => invoke<void>('cf_ssl_change',{id,zone,confirmedName,change}),
  registration: (id:string,domain:string) => invoke<Registration>('cf_registration',{id,domain}),
  registrations: (id: string, cursor?: string) => invoke<Registrations>('cf_registrations', {id, cursor}),
}

export function expiry(value: string | null | undefined, now = Date.now()) {
  const timestamp = value ? Date.parse(value) : NaN
  if (!Number.isFinite(timestamp)) return undefined
  return { timestamp, expired: timestamp <= now, days: Math.ceil(Math.max(0, timestamp - now) / 86400000) }
}

export function registrationExpiry(registration: Registration, now = Date.now()) {
  return registration.status === 'active' || registration.status === 'expired'
    ? expiry(registration.expiresAt, now) : undefined
}
