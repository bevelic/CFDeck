import { useEffect, useState } from 'react'
import { Upload } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { androidNative, shareApi, type SharedFile, type ShareSnapshot } from '../../model/android'
import { errorText } from '../../model/live'

export function useAndroidShare(onIncoming: () => void) {
  const [snapshot, setSnapshot] = useState<ShareSnapshot>({ files: [], rejected: 0 })
  useEffect(() => {
    if (!androidNative()) return
    let active = true, busy = false
    let seen = new Set<string>()
    let totalRejected = 0
    async function refresh() {
      if (busy || !active || document.visibilityState !== 'visible') return
      busy = true
      try {
        const next = await shareApi.list()
        if (!active) return
        const incoming = next.files.some(file => !seen.has(file.id))
        if (incoming || next.files.length !== seen.size || next.rejected !== totalRejected) {
          seen = new Set(next.files.map(file => file.id))
          totalRejected = next.rejected
          setSnapshot(next)
        }
        if (incoming) onIncoming()
      } catch { /* 应用进入后台时插件不可用，回到前台时再试。 */ }
      finally { busy = false }
    }
    void refresh()
    const tick = window.setInterval(() => { void refresh() }, 2200)
    document.addEventListener('visibilitychange', refresh)
    return () => { active = false; window.clearInterval(tick); document.removeEventListener('visibilitychange', refresh) }
  }, [onIncoming])
  return {
    snapshot,
    remove: async (id: string) => {
      await shareApi.discard(id)
      setSnapshot(current => ({ ...current, files: current.files.filter(file => file.id !== id) }))
    },
  }
}

export function ShareInbox({ snapshot, onRemove, onFile }: {
  snapshot: ShareSnapshot; onRemove: (id: string) => Promise<void>; onFile: (file: File) => void
}) {
  const { t, language } = useLanguage()
  const [busy, setBusy] = useState('')
  const [notice, setNotice] = useState('')
  const [dismissed, setDismissed] = useState(0)
  async function select(item: SharedFile, read: boolean) {
    if (busy) return
    setBusy(item.id); setNotice('')
    try {
      const file = read ? await shareApi.read(item) : undefined
      await onRemove(item.id)
      if (file) onFile(file)
    } catch (problem) { setNotice(errorText(problem)) }
    finally { setBusy('') }
  }
  const rejected = snapshot.rejected - dismissed
  if (!snapshot.files.length && rejected <= 0 && !notice) return null
  return <section className="panel" aria-labelledby="share-inbox">
    <div className="panel-head"><h2 id="share-inbox"><Upload size={16}/> {t('Shared files')}</h2></div>
    <p className="muted">{t('Android keeps shared files here briefly. Choose a file to review before uploading.')}</p>
    {rejected > 0 && <div className="notice" role="status"><span>{t('{count} shared file(s) unavailable. Send up to four files, no more than 16 MiB each.', { count: rejected })}</span>
      <Button onClick={() => setDismissed(snapshot.rejected)}>{t('Dismiss')}</Button></div>}
    {snapshot.files.map(file => <div key={file.id} className="record">
      <span className="record-name"><strong>{file.name}</strong><small>{file.size.toLocaleString(language)} {t('bytes')}</small></span>
      <Button disabled={!!busy} onClick={() => void select(file, true)}>{t('Review shared file')}</Button>
      <Button disabled={!!busy} onClick={() => void select(file, false)}>{t('Discard')}</Button>
    </div>)}
    {notice && <p role="alert" className="notice">{t(notice)}</p>}
  </section>
}
