import { invoke } from '@tauri-apps/api/core'

export const partBytes = 8 * 1024 * 1024
export const maxUploadBytes = partBytes * 10_000
export type ObjectEntry = { key: string; size: number; lastModified?: string | null; etag?: string | null }
export type ObjectInfo = { size: number | null; contentType: string | null; lastModified: string | null; etag: string | null }
export const maxDownloadBytes = 256 * 1024 * 1024
export type ObjectPage = { objects: ObjectEntry[]; prefixes: string[]; cursor: string | null }
export type ObjectVersion = {key:string;etag:string}
export type ObjectRemoval = {key:string;outcome:'removed'|'absent'|'changed'|'rejected'|'unverified'}
export type IncomingFile = { file: File; source: "clipboard" | "share" | "menu-bar" }
export type R2Domain = { domain: string; enabled: boolean; status: { ownership: string; ssl: string } }
export type R2DomainChange =
  | { operation: 'attach'; zone: string; domain: string }
  | { operation: 'detach'; domain: string; previous: boolean }
  | { operation: 'access'; domain: string; previous: boolean; enabled: boolean }
export type R2Class = 'Standard'|'InfrequentAccess'
export type R2Bucket = {name:string;creationDate:string|null;location:string|null;jurisdiction:string|null;storageClass:R2Class|null}
export type R2BucketChange =
  | {operation:'create';name:string;storageClass:R2Class}
  | {operation:'setClass';name:string;createdAt:string;previous:R2Class;storageClass:R2Class}
  | {operation:'remove';name:string;createdAt:string;confirmedName:string}
export type R2Cors = {rules:unknown[];fingerprint:string}
export type R2CorsChange = {operation:'replace';fingerprint:string;policy:string}|{operation:'clear';fingerprint:string}

export function servingOrigin(domain?: R2Domain) {
  if (!domain?.enabled || domain.status.ownership !== 'active' || domain.status.ssl !== 'active') return
  if (!domain.domain.includes('.') || !domain.domain.split('.').every(label => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/i.test(label))) return
  return 'https://' + domain.domain
}

export type UploadTarget = { id: string; bucket: string; key: string }
export type UploadTicket = { uploadId: string; marker: string }
export type UploadPart = { number: number; etag: string }

// 只有服务端确认 ETag 的分片才计入进度。重试时可重发同一分片号。
export async function sendParts(file: Blob, confirmed: UploadPart[], sender: (number: number, block: Blob) => Promise<string>, paused: () => boolean, onProgress: () => void) {
  const total = Math.ceil(file.size / partBytes)
  while (confirmed.length < total && !paused()) {
    const index = confirmed.length
    const etag = await sender(index + 1, file.slice(index * partBytes, (index + 1) * partBytes))
    confirmed.push({number: index + 1, etag})
    onProgress()
  }
  return confirmed.length === total && !paused()
}

export function isUnknownUpload(error: unknown) {
  return typeof error === 'object' && error !== null && 'kind' in error && error.kind === 'unknown_outcome'
}

function metadata({id, bucket, key}: UploadTarget) {
  return {'x-cfdeck-profile': id, 'x-cfdeck-bucket': bucket, 'x-cfdeck-key': encodeURIComponent(key)}
}

export function publicObjectUrl(base: string, key: string) {
  let origin: URL
  try { origin = new URL(base) } catch { return }
  if (origin.protocol !== 'https:' || origin.pathname !== '/' || origin.search || origin.hash || origin.username || origin.password) return
  if (key.split('/').some(part => part === '.' || part === '..')) return
  const escaped = key.split('/').map(part => encodeURIComponent(part).replace(/[()]/g, c => c === '(' ? '%28' : '%29'))
  return origin.origin + '/' + escaped.join('/')
}

export const storageApi = {
  buckets:(id:string,cursor?:string,filter?:string)=>invoke<{items:R2Bucket[];cursor:string|null}>('r2_buckets',{id,cursor,filter}),
  changeBucket:(id:string,change:R2BucketChange)=>invoke<void>('r2_bucket_change',{id,change}),
  cors:(id:string,bucket:string)=>invoke<R2Cors>('r2_cors',{id,bucket}),
  changeCors:(id:string,bucket:string,change:R2CorsChange)=>invoke<void>('r2_cors_change',{id,bucket,change}),
  domains: (id: string, bucket: string) => invoke<R2Domain[]>('r2_domains', {id, bucket}),
  changeDomain: (id: string, bucket: string, change: R2DomainChange) => invoke<void>('r2_domain_change', {id, bucket, change}),
  list: (id: string, bucket: string, prefix: string, cursor?: string) => invoke<ObjectPage>('r2_objects', {id, bucket, prefix, cursor}),
  info: (id: string, bucket: string, key: string) => invoke<ObjectInfo>('r2_object_info', {id, bucket, key}),
  download: (id: string, bucket: string, key: string, etag: string) => invoke<boolean>('r2_download', {id, bucket, key, etag}),
  put: async (target: UploadTarget, file: File) => invoke<void>('r2_put', await file.arrayBuffer(), {
    headers: {...metadata(target), 'x-cfdeck-media': file.type},
  }),
  begin: (target: UploadTarget, media: string) => invoke<UploadTicket>('r2_begin', {...target, media}),
  part: async (target: UploadTarget, uploadId: string, number: number, block: Blob) => invoke<string>('r2_part', await block.arrayBuffer(), {
    headers: {...metadata(target), 'x-cfdeck-upload': encodeURIComponent(uploadId), 'x-cfdeck-part': String(number)},
  }),
  complete: (target: UploadTarget, ticket: UploadTicket, parts: UploadPart[]) => invoke<void>('r2_complete', {...target, ticket, parts}),
  verify: (target: UploadTarget, marker: string) => invoke<boolean>('r2_verify', {...target, marker}),
  abort: (target: UploadTarget, uploadId: string) => invoke<void>('r2_abort', {...target, uploadId}),
  remove: (id: string, bucket: string, targets: ObjectVersion[]) => invoke<ObjectRemoval[]>('r2_delete', {id, bucket, targets}),
  copy: (id:string,bucket:string,source:ObjectVersion,destination:string)=>invoke<void>('r2_copy',{id,bucket,source,destination}),
}
