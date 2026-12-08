import { useCallback, useEffect, useRef, useState } from 'react'
import { Cable, RotateCcw, ShieldCheck } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import type { TunnelTarget } from '../../model/dns'
import { cloudflareCredential, type Profile } from '../../model/live'
import { sampleApps, samplePolicies, sampleTunnel, sampleTunnels, trustApi, type Tunnel } from '../../model/zeroTrust'
import { TunnelControls, TunnelIngress, TunnelNameForm, TunnelPrivateRoutes } from './TunnelManagement'
import { useProviderQuery } from '../../model/useProviderQuery'
import { Pagination } from '../../components/Pagination'
import { VirtualNetworks } from './VirtualNetworks'
import { ConnectorDetails, TunnelDeployment } from './TunnelConnectors'
import { TunnelDnsBinding } from './TunnelDnsBinding'
import { ReusableAccessPolicies } from './ReusableAccessPolicies'
import { ScopedAccessPolicy } from './ScopedAccessPolicy'
import { AccessAppEditor, ManageAccessApp } from './AccessAppManagement'

export function ZeroTrust({profile,onSettings,target,clearTarget}: {profile?:Profile;onSettings?:()=>void;target?:TunnelTarget;clearTarget?:()=>void}) {
  const {t} = useLanguage()
  const id = profile?.id
  const tunnel = cloudflareCredential(profile, 'tunnel')
  const access = cloudflareCredential(profile, 'access')
  const needsToken = (title: string) => <section className="panel stack"><h2>{title}</h2>
    <p>{t('Connect a Cloudflare credential in settings.')}</p><Button onClick={onSettings}>{t('Profile settings')}</Button>
  </section>
  return <div className="stack">
    {!profile || tunnel ? <>
      <Tunnels key={(id??'sample')+':'+(target?.sequence??'all')} id={id} canWrite={!!tunnel?.allowWrites} onSettings={onSettings} target={target} clearTarget={clearTarget}/>
      {id && <VirtualNetworks id={id} canWrite={!!tunnel?.allowWrites}/>}
    </> : needsToken('Cloudflare Tunnel')}
    {!profile || access ? <>
      <Access key={id} id={id} canWrite={!!access?.allowWrites}/>
      {id && <ReusableAccessPolicies key={id} id={id} canWrite={!!access?.allowWrites}/>}
    </> : needsToken('Cloudflare Access')}
  </div>
}

function Tunnels({id,canWrite,onSettings,target,clearTarget}: {id?:string;canWrite:boolean;onSettings?:()=>void;target?:TunnelTarget;clearTarget?:()=>void}) {
  const {t} = useLanguage()
  const panel=useRef<HTMLElement>(null)
  useEffect(()=>{if(target) panel.current?.focus()},[target])
  const [page,setPage] = useState(1)
  const [selected,setSelected] = useState(target?.tunnelId??'')
  const [filters,setFilters] = useState({name:'',status:''})
  const [creating,setCreating] = useState(false)
  const [note,setNote] = useState('')
  const load = useCallback(() => trustApi.tunnels(id!,page,filters.name,filters.status,target?.tunnelId),[id,page,filters,target?.tunnelId])

  const query = useProviderQuery(id ? load : undefined)
  const list = id ? query.data : sampleTunnels
  const changed = (message: string) => {
    setSelected(''); setCreating(false); setNote(message)
    query.refresh()
  }
  const deleted = (count:number) => {
    if (page > 1 && count === 1) setPage(page - 1)
    changed('Tunnel deletion confirmed by Cloudflare.')
  }
  return <section className="panel stack" ref={panel} tabIndex={target?-1:undefined} aria-label="Cloudflare Tunnel">
    <div className="panel-head"><h2>Cloudflare Tunnel</h2>{!id && <span className="eyebrow">{t('SYNTHETIC')}</span>}
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    <p className="muted">{t('Tunnel health comes from Cloudflare. A healthy tunnel does not guarantee that its upstream service is reachable.')}</p>
    {target&&<div className="actions">
      {target.hostname&&<small className="mono">{target.hostname}</small>}
      <Button onClick={clearTarget}>{t('Back to all tunnels')}</Button>
    </div>}
    {id && !target && <form className="actions" onSubmit={event=>{
      event.preventDefault()
      const data = new FormData(event.currentTarget)
      setSelected(''); setPage(1); setFilters({name:String(data.get('name')).trim(),status:String(data.get('status'))})
    }}>
      <label>{t('Tunnel name')}<input name="name" maxLength={128} type="search"/></label>
      <label>{t('Status')}<select name="status" defaultValue="">
        <option value="">{t('All statuses')}</option>
        {['healthy','degraded','down','inactive'].map(status=><option key={status} value={status}>{t(status)}</option>)}
      </select></label>
      <Button type="submit">{t('Filter tunnels')}</Button>
      {canWrite && <Button type="button" onClick={()=>{setNote('');setCreating(value=>!value)}} aria-expanded={creating}>{t('Create tunnel')}</Button>}
    </form>}
    {creating && id && canWrite && <TunnelNameForm id={id} onCancel={()=>setCreating(false)} onSaved={changed}/>}
    {note && <p className="notice" role="status">{t(note)}</p>}
    {typeof list === 'string' ? <p className="notice" role="alert">{t(list)}</p>
      : !list ? <p aria-busy="true">{t('Loading Cloudflare tunnels…')}</p>
      : <>
        {list.items.map(tunnel => <div key={tunnel.id}>
          <div className="record"><Cable size={16}/><span className="record-name"><strong>{tunnel.name}</strong>
            <small>{t(tunnel.configSrc === 'local' ? 'Local configuration' : tunnel.configSrc === 'cloudflare' ? 'Managed by Cloudflare' : 'Unknown source')}</small>
          </span><span className="tag">{t(tunnel.status ?? 'Unknown')}</span>
          <Button aria-expanded={selected===tunnel.id} onClick={() => setSelected(value => value===tunnel.id ? '' : tunnel.id)}>{t('Tunnel details')}</Button></div>
          {selected===tunnel.id && <TunnelDetails id={id} tunnel={tunnel} canWrite={canWrite}/>}
          {selected===tunnel.id && id && <>
            <TunnelPrivateRoutes id={id} tunnel={tunnel.id} canWrite={canWrite}/>
            <TunnelControls id={id} tunnel={tunnel} canWrite={canWrite} onSettings={onSettings} onChanged={changed} onDeleted={()=>deleted(list.items.length)}/>
          </>}
        </div>)}
        {!list.items.length && <p>{t('No tunnels returned.')}</p>}
        <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={next=>{setSelected('');setPage(next)}}/>
      </>}
  </section>
}

function TunnelDetails({id,tunnel,canWrite}: {id?:string;tunnel:Tunnel;canWrite:boolean}) {
  const {t} = useLanguage()
  const load = useCallback(() => trustApi.tunnel(id!,tunnel.id),[id,tunnel.id])
  const query = useProviderQuery(id ? load : undefined)
  const detail = id ? query.data : sampleTunnel(tunnel.id)
  return <div className="stack">
    {!detail ? <p aria-busy="true">{t('Loading tunnel details…')}</p>
      : typeof detail === 'string' ? <p role="alert">{t(detail)}</p>
      : <>
        <h3>{t('Connectors')}</h3>
        {'Ok' in detail.connectors ? <>
          {detail.connectors.Ok.map((connector,index) => <div className="record" key={connector.id ?? index}>
            <span className="record-name"><strong>{connector.id ?? t('Unknown')}</strong>
              <small>{connector.version ?? t('Unknown')}{connector.runAt && ` · ${connector.runAt}`}</small>
            </span>
            {connector.connections?.map((connection,i) => <span className="tag" key={connection.id ?? i}>
              {connection.coloName ?? t('Unknown')}
            </span>)}
            {!connector.connections?.length && <span className="tag">{t(connector.connections ? 'No edge connections' : 'Unknown')}</span>}
            {id && connector.id && <ConnectorDetails id={id} tunnel={tunnel.id} connector={connector.id} canWrite={canWrite} onChanged={query.refresh}/>}
          </div>)}
          {!detail.connectors.Ok.length && <p>{t('No connectors returned.')}</p>}
        </> : <p role="alert">{t(detail.connectors.Err.message)}</p>}
        <h3>{t('Public hostname mappings')}</h3>
        {'Ok' in detail.ingress ? <>
          {detail.ingress.Ok.map((mapping,i) => <div className="record" key={i}><span className="record-name">
            <strong>{mapping.hostname}</strong><small>{mapping.path || '/'} · {mapping.service ?? t('Unknown')}</small>
          </span></div>)}
          {!detail.ingress.Ok.length && <p>{t('No public hostname mappings returned.')}</p>}
        </> : <p className="muted">{t(detail.ingress.Err.message)}</p>}
      </>}
    {id && canWrite && tunnel.configSrc === 'cloudflare' && <TunnelIngress id={id} tunnel={tunnel.id} onUpdated={query.refresh}/>}
    {id && <TunnelDnsBinding id={id} tunnel={tunnel.id} canWrite={canWrite}
      hostnames={detail && typeof detail!=='string' && 'Ok' in detail.ingress?[...new Set(detail.ingress.Ok.map(row=>row.hostname))]:[]}/>}
    {id && canWrite && tunnel.configSrc === 'cloudflare' && <TunnelDeployment id={id} tunnel={tunnel}/>}
    {id && <div className="actions"><Button disabled={!detail} onClick={query.refresh}>{t('Refresh details')}</Button></div>}
  </div>
}

function Access({id,canWrite}: {id?:string;canWrite:boolean}) {
  const {t} = useLanguage()
  const [page,setPage] = useState(1)
  const [selected,setSelected] = useState('')
  const [creating,setCreating] = useState(false)
  const [notice,setNotice] = useState('')
  const load = useCallback(() => trustApi.apps(id!,page),[id,page])
  const query = useProviderQuery(id ? load : undefined)
  const list = id ? query.data : sampleApps
  function changed() {setCreating(false);setSelected('');setNotice('Cloudflare confirmed the Access application change.');query.refresh()}
  return <section className="panel stack">
    <div className="panel-head"><h2>Cloudflare Access</h2>{!id && <span className="eyebrow">{t('SYNTHETIC')}</span>}
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    <p className="muted">{t('Policy decisions show configuration. CFDeck does not test sign-in or effective access.')}</p>
    {notice && <p role="status">{t(notice)}</p>}
    {id && canWrite && !creating && <div><Button onClick={()=>{setNotice('');setSelected('');setCreating(true)}}>{t('Create self-hosted Access app')}</Button></div>}
    {id && canWrite && creating && <AccessAppEditor id={id} onChanged={changed} onClose={()=>setCreating(false)}/>}
    {typeof list === 'string' ? <p className="notice" role="alert">{t(list)}</p>
      : !list ? <p aria-busy="true">{t('Loading Access apps…')}</p>
      : <>
        {list.items.map(app => <div key={app.id}>
          <div className="record"><ShieldCheck size={16}/><span className="record-name"><strong>{app.name || app.id}</strong>
            <small>{Array.from(new Set((app.destinations?.length
              ? app.destinations.map(destination=>destination.uri || destination.hostname || destination.cidr || destination.worker_id || destination.type)
              : [...(app.selfHostedDomains ?? []),app.domain]).filter(Boolean))).join(' · ') || t(app.type ?? 'Unknown')}</small>
          </span><Button disabled={creating} aria-expanded={selected===app.id} onClick={() => setSelected(value=>value===app.id ? '' : app.id)}>{t('View policies')}</Button></div>
          {selected===app.id && <>{id && <AccessAppDetails id={id} app={app.id}/>}<AccessPolicies key={app.id} id={id} app={app.id} canWrite={canWrite && app.type==='self_hosted'}/>
            {id && canWrite && app.type==='self_hosted' && <ManageAccessApp id={id} app={app.id} appName={app.name??app.id} onChanged={changed}/>}</>}
        </div>)}
        {!list.items.length && <p>{t('No Access apps returned.')}</p>}
        <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={next=>{setSelected('');setPage(next)}}/>
      </>}
  </section>
}

function AccessAppDetails({id,app}: {id:string;app:string}) {
  const {t}=useLanguage()
  const load=useCallback(()=>trustApi.app(id,app),[id,app])
  const query=useProviderQuery(load)
  const data=query.data
  const flag=(value:boolean|null)=>t(value === null ? 'Unknown' : value ? 'Enabled' : 'Disabled')
  return <div className="notice">
    <h3>{t('Application settings')}</h3>
    {!data ? <p aria-busy="true">{t('Loading application settings…')}</p>
      : typeof data === 'string' ? <p role="alert">{t(data)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
      : <ul>
        <li>{t('Session duration')}: {data.sessionDuration ?? t('Unknown')}</li>
        <li>{t('Identity providers')}: {data.allowedIdps === null ? t('Unknown') : data.allowedIdps.join(' · ') || t('None specified')}</li>
        <li>{t('Redirect to identity provider')}: {flag(data.autoRedirectToIdentity)}</li>
        <li>{t('Binding cookie')}: {flag(data.enableBindingCookie)}</li>
        <li>{t('Visible in app launcher')}: {flag(data.appLauncherVisible)}</li>
      </ul>}
  </div>
}

function AccessRuleDetails({id,app,policy}: {id:string;app:string;policy:string}) {
  const {t}=useLanguage()
  const load=useCallback(()=>trustApi.policy(id,app,policy),[id,app,policy])
  const query=useProviderQuery(load)
  const data=query.data
  if (!data) return <p aria-busy="true">{t('Loading policy conditions…')}</p>
  if (typeof data === 'string') return <p role="alert">{t(data)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
  return <dl className="notice">
    {(['include','require','exclude'] as const).map(kind=><div key={kind}>
      <dt>{t({include:'Include',require:'Require',exclude:'Exclude'}[kind])}</dt>
      <dd>{data[kind] === null ? t('Unknown') : data[kind]?.map(rule=>[t(rule.kind),...rule.values].join(': ')).join(' · ') || t('None specified')}</dd>
    </div>)}
  </dl>
}

function AccessPolicies({id,app,canWrite}: {id?:string;app:string;canWrite:boolean}) {
  const {t} = useLanguage()
  const [selected,setSelected] = useState('')
  const [page,setPage] = useState(1)
  const [manage,setManage]=useState<string|null>()
  const [saved,setSaved]=useState(false)
  const load = useCallback(() => trustApi.policies(id!,app,page),[id,app,page])
  const query = useProviderQuery(id ? load : undefined)
  const list = id ? query.data : samplePolicies
  if (!list) return <p aria-busy="true">{t('Loading Access policies…')}</p>
  if (typeof list === 'string') return <div className="notice" role="alert">{t(list)} <Button onClick={query.refresh}>{t('Retry')}</Button></div>
  return <>
    {saved && <p role="status">{t('Cloudflare confirmed the Access policy change.')}</p>}
    {id && canWrite && manage===undefined && <div><Button onClick={()=>{setSaved(false);setManage(null)}}>{t('Create app policy')}</Button></div>}
    {id && canWrite && manage!==undefined && <ScopedAccessPolicy key={manage??'new'} id={id} app={app} policy={manage} canWrite={canWrite}
      onClose={()=>setManage(undefined)} onChanged={()=>{setManage(undefined);setSelected('');setSaved(true);query.refresh()}}/>}
    {list.items.map((policy,i) => <div key={policy.id ?? i}><div className="record">
      <span className="record-name"><strong>{policy.name ?? policy.id ?? t('Unknown')}</strong>
        <small>{t('Precedence: {order}',{order:policy.precedence ?? t('Unknown')})}</small></span>
      <span className="tag">{t(policy.decision ?? 'Unknown')}</span>
      {id && policy.id && <Button aria-expanded={selected===policy.id} onClick={()=>setSelected(current=>current === policy.id ? '' : policy.id!)}>{t('View conditions')}</Button>}
      {id && canWrite && policy.id && manage===undefined && <Button onClick={()=>{setSaved(false);setManage(policy.id!)}}>{t('Manage app policy')}</Button>}
    </div>
      {id && policy.id && selected === policy.id && <AccessRuleDetails id={id} app={app} policy={policy.id}/>}
    </div>)}
    {!list.items.length && <p>{t('No Access policies returned.')}</p>}
    <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={value=>{setManage(undefined);setSelected('');setPage(value)}}/>
  </>
}
