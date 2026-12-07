import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

export const freeDailyNeurons = 10000
export const audioLimit = 2 * 1024 * 1024

export type Embedding = { dimensions: number; vector: number[] }
export type Transcript = { text: string }

export const workerAiApi = {
  neurons: (id: string) => invoke<{ day: string; count: number | null }>('cf_ai_neurons', { id }),
  catalog: (id:string,search:string,page:number) => invoke<ListPage<{name:string;description:string|null}>>('cf_ai_catalog',{id,search,page}),
  embed: (id: string, text: string) => invoke<Embedding>('cf_ai_embed', { id, text }),
  transcribe: async (id: string, audio: File) => invoke<Transcript>('cf_ai_transcribe', await audio.arrayBuffer(), {
    headers: { 'x-cfdeck-profile': id },
  }),
}

export function utcDay(time = new Date()) { return time.toISOString().slice(0, 10) }

export function neuronSnapshot(storage: Pick<Storage, 'getItem'> | undefined, profileId: string, day: string): number | undefined {
  try {
    const raw = storage?.getItem(neuronKey(profileId))
    if (!raw) return
    const saved: unknown = JSON.parse(raw)
    if (!saved || typeof saved !== 'object' || !('day' in saved) || saved.day !== day || !('used' in saved)
        || typeof saved.used !== 'number' || !Number.isSafeInteger(saved.used) || saved.used < 0) return
    return saved.used
  } catch { /* 此设备的存储不可用，或旧数据无效。 */ }
}

export function recordNeurons(storage: Pick<Storage, 'setItem'> | undefined, profileId: string, day: string, used: number) {
  if (!storage || !Number.isSafeInteger(used) || used < 0) return false
  try {
    storage.setItem(neuronKey(profileId), JSON.stringify({ day, used }))
    return true
  } catch { return false }
}

function neuronKey(id: string) { return 'cfdeck.neurons.' + id }

export function localNeuronStore(): Storage | undefined {
  try { return window.localStorage }
  catch { return undefined }
}

export function clearNeuronSnapshot(profileId: string) {
  try { localNeuronStore()?.removeItem(neuronKey(profileId)) }
  catch { /* 已禁用设备存储时无需再操作。 */ }
}
