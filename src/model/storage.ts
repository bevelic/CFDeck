import { invoke } from '@tauri-apps/api/core'

export const partBytes = 8 * 1024 * 1024
export type ObjectEntry = { key: string; size: number; lastModified?: string | null; etag?: string | null }
export type ObjectPage = { objects: ObjectEntry[]; prefixes: string[]; cursor: string | null }

export function publicObjectUrl(base: string, key: string) {
  const origin = new URL(base)
  if (origin.protocol !== 'https:' || origin.pathname !== '/' || origin.search || origin.hash || origin.username || origin.password) return
  if (key.split('/').some(part => part === '.' || part === '..')) return
  const escaped = key.split('/').map(part => encodeURIComponent(part).replace(/[()]/g, c => c === '(' ? '%28' : '%29'))
  return origin.origin + '/' + escaped.join('/')
}

export const storageApi = {
  list: (id: string, bucket: string, prefix: string, cursor?: string) => invoke<ObjectPage>('r2_objects', {id, bucket, prefix, cursor}),
  put: async (id: string, bucket: string, key: string, file: File) => invoke<void>('r2_put', await file.arrayBuffer(), {
    headers: {'x-cfdeck-profile': id, 'x-cfdeck-bucket': bucket, 'x-cfdeck-key': encodeURIComponent(key), 'x-cfdeck-media': file.type},
  }),
  remove: (id: string, bucket: string, key: string) => invoke<void>('r2_delete', {id, bucket, key}),
}
