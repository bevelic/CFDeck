import { useEffect, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { androidNetworkAccess, type LocalAccess } from '../../model/android'
import { errorText } from '../../model/live'

export function AndroidNetwork() {
  const { t } = useLanguage()
  const [state,setState] = useState<LocalAccess>()
  const [busy,setBusy] = useState(false)
  const [error,setError] = useState('')
  useEffect(() => {
    let active = true
    function check() {
      void androidNetworkAccess(false).then(
        data => { if (active) {setState(data.state);setError('')} },
        failure => { if (active) setError(errorText(failure)) },
      )
    }
    check()
    window.addEventListener('focus',check)
    return () => {active = false;window.removeEventListener('focus',check)}
  },[])
  if (state === 'notRequired') return null
  async function request() {
    setBusy(true); setError('')
    try {setState((await androidNetworkAccess(true)).state)}
    catch (failure) {setError(errorText(failure))}
    finally {setBusy(false)}
  }
  return <section className="panel">
    <div className="panel-head"><h2>{t('Android local network')}</h2></div>
    <p className="muted">{t('Allow local network access for private Headscale or Pangolin instances, or for a proxy on your LAN.')}</p>
    {state === 'denied' && <Button disabled={busy} onClick={() => void request()}>{t('Request local network access')}</Button>}
    {state === 'denied' && <p className="muted">{t('If Android does not show a prompt, grant Local network access in the system app settings.')}</p>}
    {state === 'granted' && <p role="status">{t('Local network access granted')}</p>}
    {error && <p role="alert" className="notice">{t(error)}</p>}
  </section>
}
