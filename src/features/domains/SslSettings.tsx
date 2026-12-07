import { useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { certificateApi, sslModes, type Mode, type Ssl, type SslChange } from '../../model/certificates'
import { errorText } from '../../model/live'
import type { Zone } from '../../model/types'

const labels:Record<string,string>={auto:'Automatic',custom:'Custom',off:'Off',flexible:'Flexible',full:'Full',strict:'Full (strict)',origin_pull:'Strict (SSL-Only Origin Pull)'}

function valueLabel(value:string|undefined) { return value ? labels[value] ?? value : 'Unknown' }

export function SslSettings({id,zone,data,canWrite,onUpdated}: {id?:string;zone:Zone;data?:Ssl;canWrite:boolean;onUpdated:()=>void}) {
  const {t}=useLanguage()
  const [pending,setPending]=useState<SslChange>()
  const [confirmation,setConfirmation]=useState('')
  const [replacement,setReplacement]=useState(false)
  const [feedback,setFeedback]=useState<{ok:boolean;text:string}>()
  const [busy,setBusy]=useState(false)
  const mode=data?.mode.state==='available'?data.mode.result:undefined
  const auto=data?.automation.state==='available'?data.automation.result:undefined
  const universal=data?.universal.state==='available'?data.universal.result.enabled:undefined
  const universalOff=pending?.operation==='universal'&&!pending.enabled

  function review(change:SslChange) {
    setPending(change);setConfirmation('');setReplacement(false);setFeedback(undefined)
  }
  async function apply() {
    if (!pending||!id||!canWrite||busy||confirmation.trim().toLowerCase()!==zone.name.toLowerCase()||(universalOff&&!replacement)) return
    setBusy(true);setFeedback(undefined)
    try {
      await certificateApi.sslChange(id,zone.id,confirmation,pending.operation==='universal'?{...pending,replacementChecked:replacement}:pending)
      setFeedback({ok:true,text:'Cloudflare confirmed the SSL change.'})
    } catch (problem) {setFeedback({ok:false,text:errorText(problem)})}
    finally {setBusy(false);setPending(undefined);onUpdated()}
  }
  return <>
    {feedback && <p className="notice" role={feedback.ok?'status':'alert'}>{t(feedback.text)}</p>}
    {data && <>
      <div className="record">
        <strong className="record-name">{t('SSL/TLS selection')}</strong><span className="tag">{t(valueLabel(auto?.value))}</span>
        {canWrite && id && auto?.editable===true && (auto.value==='auto'||auto.value==='custom') &&
          <Button disabled={!!pending} onClick={()=>review({operation:'automation',expected:auto.value as 'auto'|'custom',modifiedOn:auto.modifiedOn??null,value:auto.value==='auto'?'custom':'auto'})}>
            {t(auto.value==='auto'?'Use Custom SSL/TLS':'Use Automatic SSL/TLS')}
          </Button>}
      </div>
      {data.automation.state==='unavailable' && <p role="alert" className="muted">{t(data.automation.result.message)}</p>}
      <div className="record">
        <strong className="record-name">{t('SSL/TLS encryption mode')}</strong><span className="tag">{t(valueLabel(mode?.value))}</span>
        {canWrite && id && mode?.editable===true && auto?.value==='custom' &&
          <form className="actions" onSubmit={event=>{
            event.preventDefault()
            const value=String(new FormData(event.currentTarget).get('mode')) as Mode
            if(sslModes.includes(value)&&value!==mode.value) review({operation:'encryption',value,expected:mode.value,modifiedOn:mode.modifiedOn??null})
          }}>
            <label className="inline-label">{t('New encryption mode')}<select name="mode" defaultValue="" required disabled={!!pending}>
              <option value="">{t('Select a mode')}</option>
              {sslModes.filter(value=>value!==mode.value).map(value=><option key={value} value={value}>{t(valueLabel(value))}</option>)}
            </select></label>
            <Button type="submit" disabled={!!pending}>{t('Review SSL change')}</Button>
          </form>}
      </div>
      {data.mode.state==='unavailable' && <p role="alert" className="muted">{t(data.mode.result.message)}</p>}
      <div className="record">
        <strong className="record-name">Universal SSL</strong><span className="tag">{t(universal==null?'Unknown':universal?'Enabled':'Disabled')}</span>
        {canWrite && id && typeof universal==='boolean' && <Button disabled={!!pending} onClick={()=>review({operation:'universal',enabled:!universal,expected:universal,replacementChecked:false})}>
          {t(universal?'Disable Universal SSL':'Enable Universal SSL')}
        </Button>}
      </div>
      {data.universal.state==='unavailable' && <p role="alert" className="muted">{t(data.universal.result.message)}</p>}
    </>}
    {pending && <form className="notice stack" onSubmit={event=>{event.preventDefault();void apply()}}>
      <strong>{zone.name} · {t(pending.operation==='universal'
        ? pending.enabled?'Enable Universal SSL':'Disable Universal SSL' : valueLabel(pending.value))}</strong>
      {pending.operation==='encryption' && <p>{t(pending.value==='off'?'Off disables HTTPS for all visitors using Cloudflare for this zone.'
        : pending.value==='flexible'?'Flexible sends traffic from Cloudflare to your origin without TLS.'
          : pending.value==='strict'?'Full (strict) requires a valid TLS certificate on the origin. An incompatible origin can stop serving traffic.'
            :'Full encrypts the connection to your origin without validating the origin certificate.')}</p>}
      {pending.operation==='automation' && <p>{t(pending.value==='auto'?'Cloudflare can automatically upgrade this zone’s encryption mode.'
        :'Custom keeps the current encryption mode until you change it. Review the origin before selecting another mode.')}</p>}
      {pending.operation==='universal' && <p>{t(pending.enabled?'Enabling Universal SSL starts certificate provisioning. A certificate may not be active immediately.'
        :'Disabling Universal SSL removes its edge certificates. Without a replacement, HTTPS can stop working on proxied hostnames.')}</p>}
      {universalOff && <label className="inline-label"><input type="checkbox" checked={replacement} disabled={busy} onChange={event=>setReplacement(event.target.checked)}/>{t('I checked that an active replacement covers my proxied hostnames.')}</label>}
      <label className="inline-label">{t('Type {name} to confirm',{name:zone.name})}
        <input value={confirmation} onChange={event=>setConfirmation(event.target.value)} disabled={busy} maxLength={253} autoComplete="off" autoCapitalize="none" spellCheck={false}/>
      </label>
      <div className="actions"><Button type="submit" variant={universalOff?'danger':'default'} disabled={busy||!canWrite||confirmation.trim().toLowerCase()!==zone.name.toLowerCase()||(universalOff&&!replacement)}>{t('Confirm SSL change')}</Button>
        <Button disabled={busy} onClick={()=>setPending(undefined)}>{t('Cancel')}</Button></div>
    </form>}
  </>
}
