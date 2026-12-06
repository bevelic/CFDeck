import { invoke, isTauri } from '@tauri-apps/api/core'

export type SharedFile = { id: string; name: string; mime: string; size: number }
export type ShareSnapshot = { files: SharedFile[]; rejected: number }
export type LocalAccess = 'notRequired' | 'denied' | 'granted'
export const androidNetworkAccess = (request: boolean) => invoke<{state:LocalAccess}>('native_local_network',{request})

export function androidNative() {
  return isTauri() && navigator.userAgent.includes('Android')
}

export const shareApi = {
  list: () => invoke<ShareSnapshot>('native_share_list'),
  discard: (id: string) => invoke<void>('native_share_discard', { id }),
  read: async (file: SharedFile) => {
    const bytes = await invoke<ArrayBuffer>('native_share_read', { id: file.id })
    if (bytes.byteLength !== file.size) throw new Error('The shared file is no longer available.')
    return new File([bytes], file.name, { type: file.mime })
  },
}

export function tap() {
  if (androidNative()) void invoke('native_haptic').catch(() => { /* 触觉反馈不可用时操作照常。 */ })
}

export function swipeDirection(x: number, y: number, elapsed: number) {
  if (elapsed > 850 || Math.abs(x) < 66 || Math.abs(x) < Math.abs(y) * 1.65) return undefined
  return x < 0 ? 'left' : 'right'
}
