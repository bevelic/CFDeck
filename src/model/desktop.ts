import { invoke, isTauri } from '@tauri-apps/api/core'

export function desktopNative() {
  return isTauri() && /Macintosh|Windows/.test(navigator.userAgent)
}

export function setNativeShortcut(enabled: boolean) {
  return invoke<void>('native_global_shortcut', { enabled })
}

export async function readClipboardImage() {
  const data = await invoke<ArrayBuffer>('native_clipboard_png')
  return new File([data], 'clipboard-' + Date.now() + '.png', { type: 'image/png' })
}

export function macMenuBar() {
  return desktopNative() && /Macintosh/.test(navigator.userAgent)
}

export async function readMenuBarFile() {
  const staged = await invoke<{id: string; name: string} | null>('native_tray_drop_info')
  if (!staged) return
  const bytes = await invoke<ArrayBuffer>('native_tray_drop_read', {id:staged.id})
  const types: Record<string,string> = {png:'image/png', jpg:'image/jpeg', jpeg:'image/jpeg', gif:'image/gif', webp:'image/webp', avif:'image/avif'}
  const type = types[staged.name.split('.').pop()?.toLowerCase() ?? ''] ?? 'application/octet-stream'
  return new File([bytes], staged.name, {type})
}
