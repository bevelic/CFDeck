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
