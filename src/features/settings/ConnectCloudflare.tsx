import { ArrowRight } from 'lucide-react'
import { Button } from '../../components/ui/button'
import { useLanguage } from '../../components/Language'
import { live, type Profile } from '../../model/live'

export function ConnectCloudflare({ id, busy, error, run, onConnected, onOtherServices, onDemo, onMigrate }: {
  id?: string; busy: boolean; error: string
  run: (action: () => Promise<void>) => Promise<void>
  onConnected: (profile: Profile) => void; onOtherServices: () => void; onDemo?: () => void; onMigrate?: () => void
}) {
  const { t } = useLanguage()
  return <section className="panel connect-panel" aria-labelledby="connect-cloudflare">
    <div className="panel-head"><h1 id="connect-cloudflare">{t('Connect Cloudflare')}</h1></div>
    <p className="muted">{t('Enter your Cloudflare account ID and API token to load your domains and manage DNS.')}</p>
    <form className="settings-form connect-form" aria-busy={busy} onSubmit={event => {
      event.preventDefault()
      const form = event.currentTarget
      const values = new FormData(form)
      void run(async () => {
        const connected = await live.connectCloudflare({
          id,
          accountId: String(values.get('account-id') ?? '').trim().toLowerCase(),
          token: String(values.get('token') ?? '').trim(),
          allowWrites: values.has('writes'),
        })
        form.reset()
        onConnected(connected)
      })
    }}>
      <label>{t('Cloudflare account ID')}<input name="account-id" required pattern="[0-9a-fA-F]{32}" maxLength={32} autoComplete="off" spellCheck={false} disabled={busy} placeholder={t('32 hexadecimal characters')}/></label>
      <label>{t('Cloudflare API token')}<input name="token" type="password" required maxLength={4096} autoComplete="off" disabled={busy}/></label>
      <p className="muted">{t('Give the token Zone Read and DNS Read for your domains. To edit records, also add DNS Write.')}</p>
      <label className="inline-label connect-wide"><input type="checkbox" name="writes" disabled={busy}/>{t('Allow changes after confirmation')}</label>
      <div className="actions"><Button type="submit" variant="default" disabled={busy}>{t(busy ? 'Connecting to Cloudflare…' : 'Connect and view domains')}<ArrowRight size={15}/></Button></div>
      {error && <p className="notice" role="alert">{t(error)}</p>}
    </form>
    <div className="actions connect-alternatives">
      <Button variant="ghost" disabled={busy} onClick={onOtherServices}>{t('Set up another service')}</Button>
      {onMigrate && <Button variant="ghost" disabled={busy} onClick={onMigrate}>{t('Import previous accounts')}</Button>}
      {onDemo && <Button variant="ghost" disabled={busy} onClick={onDemo}>{t('View sample data')}</Button>}
    </div>
  </section>
}
