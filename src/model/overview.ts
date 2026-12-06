import { invoke } from '@tauri-apps/api/core'
import { registrationExpiry, type Registration } from './certificates'
import type { ListPage } from './dns'

export type StorageSnapshot = {
  time: string; objects: number | null; incompleteUploads: number | null; payloadBytes: number | null; metadataBytes: number | null
}

export const overviewApi = {
  storage: (id: string) => invoke<StorageSnapshot | null>('r2_storage_snapshot', { id }),
}

export async function boundedPages<T>(load: (page: number) => Promise<ListPage<T>>, pageSize: number, max = 5) {
  const items: T[] = []
  for (let page = 1; page <= max; page++) {
    const result = await load(page)
    items.push(...result.items)
    if (result.totalPages !== null ? page >= result.totalPages : result.items.length < pageSize) return { items, partial: false }
  }
  return { items, partial: true }
}

export function onlineCounts(values: (boolean | null)[]) {
  const unknown = values.filter(value => value === null).length
  return { total: values.length, online: unknown && unknown === values.length ? null : values.filter(value => value === true).length, unknown }
}

export function nextRegistration(registrations: Registration[], now: number) {
  const candidates = registrations.flatMap(registration => {
    const info = registrationExpiry(registration, now)
    return info ? [{ ...info, domain: registration.domainName }] : []
  })
  return candidates.sort((left, right) => left.timestamp - right.timestamp)[0]
}
