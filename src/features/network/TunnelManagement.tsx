import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { trustApi, type Tunnel, type TunnelDeletePreview } from '../../model/zeroTrust'
import { useProviderQuery } from '../../model/useProviderQuery'

function changeError(problem: unknown) {
  const status = typeof problem === 'object' && problem && 'status' in problem ? problem.status : undefined
  if (status === 403) return 'This API token lacks permission for the tunnel operation.'
  return errorText(problem)
}

export function TunnelNameForm({id,tunnel,onSaved,onCancel}: {id:string;tunnel?:Tunnel;onSaved:(message:string)=>void;onCancel:()=>void}) {
  const {t} = useLanguage()
  const [busy,setBusy] = useState(false)
  const [name,setName] = useState(tunnel?.name ?? '')
  const [error,setError] = useState('')
  async function save() {
    setBusy(true); setError('')
    try {
      if (tunnel) await trustApi.rename(id,tunnel.id,tunnel.name,name.trim())
      else await trustApi.create(id,name.trim())
      onSaved(tunnel ? 'Tunnel name updated.' : 'Cloudflare-managed tunnel created. Install and configure its connector in Cloudflare.')
    } catch (problem) {
      setError(changeError(problem))
    } finally {
      setBusy(false)
    }
  }
  return <form className="notice stack" onSubmit={event=>{event.preventDefault();void save()}}>
    {!tunnel && <p>{t('This creates a Cloudflare-managed tunnel. It does not install cloudflared or publish a hostname.')}</p>}
    <label>{t('Tunnel name')}<input value={name} onChange={event=>setName(event.target.value)} required maxLength={128} disabled={busy}/></label>
    <div className="actions">
      <Button type="submit" disabled={busy || !name.trim() || name.trim() === tunnel?.name}>{t(tunnel ? 'Save name' : 'Create tunnel')}</Button>
      <Button type="button" disabled={busy} onClick={onCancel}>{t('Cancel')}</Button>
    </div>
    {error && <p role="alert">{t(error)}</p>}
  </form>
}

export function TunnelPrivateRoutes({id,tunnel}: {id:string;tunnel:string}) {
  const {t} = useLanguage()
  const [open,setOpen] = useState(false)
  const [page,setPage] = useState(1)
  const load = useCallback(()=>trustApi.privateRoutes(id,tunnel,page),[id,tunnel,page])
  const query = useProviderQuery(open ? load : undefined)
  const routes = query.data
  return <details onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t('Private routes')}</summary>
    {open && (!routes ? <p aria-busy="true">{t('Loading private routes…')}</p>
      : typeof routes === 'string' ? <p className="notice" role="alert">{t(routes)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
      : <>
        <p className="muted">{t('Remove or move these private routes in Cloudflare before deleting the tunnel.')}</p>
        {[routes.cidr,routes.hostnames].map((list,index)=><div key={index}>
          <h3>{t(index === 0 ? 'Private CIDR routes' : 'Private hostname routes')}</h3>
          {!list.items.length && <p>{t('No routes on this page.')}</p>}
          {list.items.map(row=><div className="record" key={row.id}><span className="record-name">
            <strong>{row.network ?? row.hostname ?? row.id}</strong>
            {row.virtualNetworkId && <small>{t('Virtual network')}: {row.virtualNetworkId}</small>}
          </span></div>)}
        </div>)}
        <Pagination page={page} total={routes.cidr.totalPages != null && routes.hostnames.totalPages != null
          ? Math.max(routes.cidr.totalPages,routes.hostnames.totalPages) : null}
          count={Math.max(routes.cidr.items.length,routes.hostnames.items.length)} onPage={setPage}/>
      </>)}
  </details>
}

export function TunnelControls({id,tunnel,canWrite,onSettings,onChanged,onDeleted}: {
  id:string;tunnel:Tunnel;canWrite:boolean;onSettings?:()=>void;onChanged:(message:string)=>void;onDeleted:()=>void
}) {
  const {t, language} = useLanguage()
  const [view,setView] = useState<'rename'|'delete'>()
  const [preview,setPreview] = useState<TunnelDeletePreview>()
  const [confirmed,setConfirmed] = useState(false)
  const [busy,setBusy] = useState(false)
  const [error,setError] = useState('')
  const [verify,setVerify] = useState(false)
  async function load() {
    setView('delete'); setPreview(undefined); setConfirmed(false); setError(''); setBusy(true)
    try { setPreview(await trustApi.previewDelete(id,tunnel.id)) }
    catch (problem) { setError(changeError(problem)) }
    finally { setBusy(false) }
  }
  async function remove() {
    if (!preview?.confirmation || !confirmed || !canWrite) return
    setBusy(true); setError(''); setPreview(undefined); setConfirmed(false)
    try { await trustApi.delete(id,tunnel.id,preview.confirmation,confirmed); onDeleted() }
    catch (problem) {
      const uncertain = typeof problem === 'object' && problem && 'kind' in problem && problem.kind === 'unknown_outcome'
      setVerify(!!uncertain)
      setError(changeError(problem))
    } finally { setBusy(false) }
  }
  async function checkResult() {
    setBusy(true); setError('')
    try {
      if (await trustApi.deleted(id,tunnel.id)) onDeleted()
      else setError('Cloudflare does not show a deleted record for this tunnel yet.')
    } catch (problem) { setError(changeError(problem)) }
    finally { setBusy(false) }
  }
  const flag = (value:boolean|null) => t(value === null ? 'Could not check' : value ? 'Routes found' : 'None returned')
  return <div className="stack">
    {!view && <div className="actions">
      {canWrite && <Button onClick={()=>setView('rename')}>{t('Rename tunnel')}</Button>}
      <Button variant="danger" onClick={()=>void load()}>{t('Review tunnel deletion')}</Button>
    </div>}
    {view === 'rename' && <TunnelNameForm id={id} tunnel={tunnel} onSaved={onChanged} onCancel={()=>setView(undefined)}/>}
    {view === 'delete' && <section className="notice stack" aria-label={t('Review tunnel deletion')}>
      <h3>{t('Review tunnel deletion')}</h3>
      <p><strong>{preview?.impact.name ?? tunnel.name}</strong> <code>{tunnel.id}</code></p>
      {preview && <>
        <p>{t('Account')}: <code>{preview.account}</code> · {t('Checked at {time}', {
          time:new Intl.DateTimeFormat(language === 'en' ? 'en' : 'zh-CN',{timeStyle:'medium'}).format(preview.checkedAt*1000),
        })}</p>
        <ul>
          <li>{t('Status')}: {t(preview.impact.status ?? 'Unknown')}</li>
          <li>{t('Configuration source')}: {t(preview.impact.configSource === 'local' ? 'Local configuration' : preview.impact.configSource === 'cloudflare' ? 'Managed by Cloudflare' : 'Unknown source')}</li>
          <li>{t('Connectors')}: {preview.impact.connectors ?? t('Could not check')}</li>
          <li>{t('Private CIDR routes')}: {flag(preview.impact.cidrRoutes)}</li>
          <li>{t('Private hostname routes')}: {flag(preview.impact.hostnameRoutes)}</li>
          <li>{t('Public hostname mappings')}: {preview.impact.publicHostnames === null ? t('Not visible or could not check')
            : preview.impact.publicHostnames.join(' · ') || t('None returned')}</li>
        </ul>
        <p>{t('Deletion is permanent. DNS records and Access apps are left in place. Check those settings and any local ingress before deleting.')}</p>
        {canWrite && !preview.confirmation && <p>{t('Deletion requires an inactive or down tunnel, no connectors, and verified absence of private routes.')}</p>}
        {!canWrite && <div className="actions"><p>{t('Enable confirmed writes for this credential in settings.')}</p>{onSettings && <Button onClick={onSettings}>{t('Profile settings')}</Button>}</div>}
        {canWrite && preview.confirmation && <label className="inline-label">
          <input type="checkbox" checked={confirmed} onChange={event=>setConfirmed(event.target.checked)}/>
          {t('I checked DNS, Access and local ingress where applicable, and accept that traffic may stop.')}
        </label>}
      </>}
      {busy && <p role="status">{t('Checking Cloudflare…')}</p>}
      {error && <p role="alert">{t(error)}</p>}
      <div className="actions">
        {preview?.confirmation && <Button variant="danger" disabled={!confirmed || busy || !canWrite} onClick={()=>void remove()}>{t('Delete tunnel permanently')}</Button>}
        {!verify && <Button disabled={busy} onClick={()=>void load()}>{t('Check again')}</Button>}
        {verify && <Button disabled={busy} onClick={()=>void checkResult()}>{t('Check deletion result')}</Button>}
        <Button disabled={busy} onClick={()=>{setView(undefined);setError('');setPreview(undefined);setVerify(false)}}>{t('Close')}</Button>
      </div>
    </section>}
  </div>
}
