import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { trustApi, type IngressChange, type PrivateRoute, type RouteChange, type RouteKind, type Tunnel, type TunnelDeletePreview } from '../../model/zeroTrust'
import { useProviderQuery } from '../../model/useProviderQuery'
import { NetworkPicker } from './VirtualNetworks'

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

export function TunnelPrivateRoutes({id,tunnel,canWrite}: {id:string;tunnel:string;canWrite:boolean}) {
  const {t} = useLanguage()
  const [open,setOpen] = useState(false)
  const [page,setPage] = useState(1)
  const load = useCallback(()=>trustApi.privateRoutes(id,tunnel,page),[id,tunnel,page])
  const query = useProviderQuery(open ? load : undefined)
  const routes = query.data
  const [kind,setKind] = useState<RouteKind>('cidr')
  const [pending,setPending] = useState<RouteChange>()
  const [editing,setEditing] = useState<{row:PrivateRoute;kind:RouteKind;target:string}>()
  const [destination,setDestination] = useState<Tunnel>()
  const [busy,setBusy] = useState(false)
  const [error,setError] = useState('')
  const [note,setNote] = useState('')
  async function save() {
    if (!pending || !canWrite || busy) return
    setBusy(true);setError('');setNote('')
    try {
      await trustApi.changeRoute(id,tunnel,pending)
      setPending(undefined);setEditing(undefined);setDestination(undefined);setNote('Private route change confirmed.')
    } catch (problem) {
      setPending(undefined);setEditing(undefined);setDestination(undefined);setError(errorText(problem))
    } finally {setBusy(false);query.refresh()}
  }
  return <details onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t('Private routes')}</summary>
    {open && (!routes ? <p aria-busy="true">{t('Loading private routes…')}</p>
      : typeof routes === 'string' ? <p className="notice" role="alert">{t(routes)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
      : <>
        <p className="muted">{t('Move or remove private routes before deleting a tunnel. Changing a route can interrupt traffic.')}</p>
        {[routes.cidr,routes.hostnames].map((list,index)=><div key={index}>
          <h3>{t(index === 0 ? 'Private CIDR routes' : 'Private hostname routes')}</h3>
          {!list.items.length && <p>{t('No routes on this page.')}</p>}
          {list.items.map(row=><div className="record" key={row.id}><span className="record-name">
            <strong>{row.network ?? row.hostname ?? row.id}</strong>
            {row.comment && <small>{row.comment}</small>}
            {row.virtualNetworkId && <small>{t('Virtual network')}: {row.virtualNetworkId}</small>}
          </span>
            {canWrite && (row.network || row.hostname) && <div className="actions">
              <Button disabled={busy || !!pending || !!editing} onClick={()=>{
                setDestination(undefined);setEditing({row,kind:index===0?'cidr':'hostname',target:(row.network ?? row.hostname)!})
              }}>{t('Edit private route')}</Button>
              <Button variant="danger" disabled={busy || !!pending || !!editing} onClick={()=>setPending({
                operation:'remove',kind:index === 0 ? 'cidr' : 'hostname',route:row.id,expectedTarget:(row.network ?? row.hostname)!,expectedNetwork:row.virtualNetworkId,
              })}>{t('Remove route')}</Button>
            </div>}
          </div>)}
        </div>)}
        <Pagination page={page} total={routes.cidr.totalPages != null && routes.hostnames.totalPages != null
          ? Math.max(routes.cidr.totalPages,routes.hostnames.totalPages) : null}
          count={Math.max(routes.cidr.items.length,routes.hostnames.items.length)} onPage={next=>{if (!busy && !pending && !editing) setPage(next)}}/>
        {canWrite && editing && !pending && <form className="notice stack" onSubmit={event=>{
          event.preventDefault()
          const form=new FormData(event.currentTarget)
          setPending({operation:'edit',kind:editing.kind,route:editing.row.id,expectedTarget:editing.target,
            expectedNetwork:editing.row.virtualNetworkId,expectedComment:editing.row.comment,target:String(form.get('target')).trim(),
            virtualNetwork:String(form.get('network') ?? '')||null,comment:String(form.get('comment')).trim(),destinationTunnel:destination?.id ?? null})
        }}>
          <label>{t(editing.kind==='cidr'?'Network CIDR':'Private hostname')}
            <input name="target" defaultValue={editing.target} required maxLength={253}/>
          </label>
          <label>{t('Route comment')}<input name="comment" defaultValue={editing.row.comment??''} maxLength={256}/></label>
          {editing.kind==='cidr' && <NetworkPicker id={id} keep/>}
          <TunnelPicker id={id} source={tunnel} target={destination} select={setDestination}/>
          <div className="actions"><Button type="submit">{t('Review change')}</Button>
            <Button onClick={()=>{setEditing(undefined);setDestination(undefined)}}>{t('Cancel')}</Button></div>
        </form>}
        {canWrite && !pending && !editing && <form className="actions" onSubmit={event=>{
          event.preventDefault()
          const form = new FormData(event.currentTarget)
          setPending({operation:'add',kind,target:String(form.get('target')).trim(),virtualNetwork:String(form.get('network') ?? '').trim()||null})
        }}>
          <label>{t('Route type')}<select value={kind} onChange={event=>setKind(event.target.value === 'cidr' ? 'cidr' : 'hostname')}>
            <option value="cidr">CIDR</option><option value="hostname">{t('Private hostname')}</option>
          </select></label>
          <label>{t(kind === 'cidr' ? 'Network CIDR' : 'Private hostname')}<input key={kind} name="target" required placeholder={kind === 'cidr' ? '192.0.2.0/24' : 'nas.example.com'}/></label>
          {kind === 'cidr' && <NetworkPicker id={id}/>}
          <Button type="submit" disabled={busy}>{t('Review new route')}</Button>
        </form>}
        {pending && <div className="notice">
          <p>{pending.operation==='edit' ? pending.destinationTunnel && destination
            ? t('Move {target} to {tunnel}? This may interrupt private traffic.',{target:pending.target,tunnel:destination.name})
            : t('Save changes to the route for {target}? This may interrupt private traffic.',{target:pending.target})
            : t(pending.operation === 'add' ? 'Route private traffic for {target} through this tunnel?' : 'Remove the private route for {target}? This may interrupt traffic.',{target:pending.operation === 'add' ? pending.target : pending.expectedTarget})}</p>
          <Button variant={pending.operation === 'remove' ? 'danger' : 'default'} disabled={busy} onClick={()=>void save()}>{t('Confirm')}</Button>
          <Button disabled={busy} onClick={()=>{setPending(undefined);setEditing(undefined);setDestination(undefined)}}>{t('Cancel')}</Button>
        </div>}
        {error && <p role="alert">{t(error)}</p>}{note && <p role="status">{t(note)}</p>}
      </>)}
  </details>
}

function TunnelPicker({id,source,target,select}: {id:string;source:string;target:Tunnel|undefined;select:(value:Tunnel|undefined)=>void}) {
  const {t}=useLanguage()
  const [page,setPage]=useState(1)
  const load=useCallback(()=>trustApi.tunnels(id,page),[id,page])
  const query=useProviderQuery(load)
  const list=query.data
  const rows=list && typeof list!=='string' ? list.items.filter(row=>row.id!==source) : []
  return <div className="stack">
    <label>{t('Destination tunnel')}<select value={target?.id??''} onChange={event=>select(rows.find(row=>row.id===event.target.value))}>
      <option value="">{t('Keep current tunnel')}</option>
      {target && !rows.some(row=>row.id===target.id) && <option value={target.id}>{target.name}</option>}
      {rows.map(row=><option key={row.id} value={row.id}>{row.name} · {t(row.status??'Unknown')}</option>)}
    </select></label>
    {typeof list==='string' ? <p role="alert">{t(list)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
      : !list ? <p aria-busy="true">{t('Loading Cloudflare tunnels…')}</p>
        : <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={setPage}/>}
  </div>
}

export function TunnelIngress({id,tunnel,onUpdated}: {id:string;tunnel:string;onUpdated:()=>void}) {
  const {t} = useLanguage()
  const [open,setOpen] = useState(false)
  const [editing,setEditing] = useState<number>()
  const [draft,setDraft] = useState<{name:string;revision:number;change:IngressChange}>()
  const [busy,setBusy] = useState(false)
  const [error,setError] = useState('')
  const load = useCallback(()=>trustApi.ingress(id,tunnel),[id,tunnel])
  const query = useProviderQuery(open ? load : undefined)
  const data = query.data
  async function save() {
    if (!draft || busy) return
    setBusy(true);setError('')
    try { await trustApi.changeIngress(id,tunnel,draft.revision,draft.change); onUpdated() }
    catch (problem) {setError(changeError(problem))}
    finally {setBusy(false);setDraft(undefined);setEditing(undefined);query.refresh()}
  }
  return <details onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t('Manage public hostnames')}</summary>
    {open && <>
      <p>{t('These settings control traffic after it reaches the tunnel. Configure public DNS and Access separately.')}</p>
      {error && <p role="alert">{t(error)}</p>}
      {!data ? <p aria-busy="true">{t('Loading public hostname mappings…')}</p>
        : typeof data === 'string' ? <p role="alert">{t(data)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
        : <>
          {data.rows.map(row=><div key={row.index} className="record">
            <span className="record-name"><strong>{row.hostname}</strong><small>{row.path || '/'} · {row.service ?? t('Unknown')}</small></span>
            <Button disabled={busy || !!draft} onClick={()=>setEditing(edit=>edit === row.index ? undefined : row.index)}>{t('Change origin')}</Button>
            <Button variant="danger" disabled={busy || !!draft} onClick={()=>setDraft({name:row.hostname,revision:data.revision,change:{operation:'remove',index:row.index}})}>{t('Remove mapping')}</Button>
            {editing === row.index && !draft && <form className="actions" onSubmit={event=>{
              event.preventDefault()
              const service=String(new FormData(event.currentTarget).get('origin')).trim()
              if (service) setDraft({name:row.hostname,revision:data.revision,change:{operation:'changeOrigin',index:row.index,service}})
            }}>
              <label>{t('Origin service')}<input defaultValue={row.service ?? ''} name="origin" maxLength={256} required/></label>
              <Button type="submit">{t('Review change')}</Button><Button type="button" onClick={()=>setEditing(undefined)}>{t('Cancel')}</Button>
            </form>}
          </div>)}
          {!draft && editing === undefined && <form className="actions" onSubmit={event=>{
            event.preventDefault()
            const form=new FormData(event.currentTarget)
            const hostname=String(form.get('hostname')).trim()
            const service=String(form.get('origin')).trim()
            if (hostname && service) setDraft({name:hostname,revision:data.revision,change:{operation:'add',hostname,service}})
          }}>
            <label>{t('Public hostname')}<input name="hostname" required maxLength={253} placeholder="app.example.com"/></label>
            <label>{t('Origin service')}<input name="origin" required maxLength={256} placeholder="http://localhost:8080"/></label>
            <Button type="submit">{t('Review new hostname mapping')}</Button>
          </form>}
        </>}
      {draft && <div className="notice">
        <p>{t(draft.change.operation === 'remove' ? 'Remove the mapping for {hostname}? DNS and Access settings will remain.' : 'Route {hostname} to {service}? This changes where public traffic is sent.',{
          hostname:draft.name,service:draft.change.operation === 'remove' ? '' : draft.change.service,
        })}</p>
        <Button variant={draft.change.operation === 'remove' ? 'danger' : 'default'} disabled={busy} onClick={()=>void save()}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>setDraft(undefined)}>{t('Cancel')}</Button>
      </div>}
    </>}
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
          <li>{t('Visible DNS aliases')}: {preview.impact.dnsAliases.join(' · ') || t(preview.impact.dnsPartial ? 'Could not check' : 'None returned')}
            {preview.impact.dnsPartial && preview.impact.dnsAliases.length > 0 && <> · {t('Partial results')}</>}</li>
          <li>{t('Possible Access applications')}: {preview.impact.accessCandidates.join(' · ') ||
            t(preview.impact.accessPartial ? 'Could not check fully' : 'No matches in the checked data')}
            {preview.impact.accessPartial && preview.impact.accessCandidates.length > 0 && <> · {t('Partial results')}</>}</li>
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
        {canWrite && preview?.confirmation && <Button variant="danger" disabled={!confirmed || busy} onClick={()=>void remove()}>{t('Delete tunnel permanently')}</Button>}
        {!verify && <Button disabled={busy} onClick={()=>void load()}>{t('Check again')}</Button>}
        {verify && <Button disabled={busy} onClick={()=>void checkResult()}>{t('Check deletion result')}</Button>}
        <Button disabled={busy} onClick={()=>{setView(undefined);setError('');setPreview(undefined);setVerify(false)}}>{t('Close')}</Button>
      </div>
    </section>}
  </div>
}
