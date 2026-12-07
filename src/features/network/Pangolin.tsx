import { useCallback, useState } from 'react'
import { Cable, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText, type Profile } from '../../model/live'
import { pangolinApi,samplePrivateResources,sampleResources,sampleSites, type PangolinBackend, type PangolinResource, type PublicChange, type PublicDetail, type TargetState } from '../../model/pangolin'
import { useProviderQuery } from '../../model/useProviderQuery'
import { Pagination } from '../../components/Pagination'

const authLabels: Record<string,string> = {
  protected:'Authentication configured',not_protected:'No authentication configured',
  transport_only:'Application authentication not applicable',unknown:'Authentication unknown',
}

export function Pangolin({profile,onSettings}: {profile?:Profile;onSettings?:()=>void}) {
  const {t} = useLanguage()
  const id = profile?.id
  const canWrite = profile?.credentials.some(item=>item.provider==='pangolin' && item.allowWrites) ?? false
  if (profile && !profile.credentials.some(item=>item.provider==='pangolin')) {
    return <section className="panel stack"><h2>Pangolin</h2>
      <p>{t('Connect a Pangolin organization in settings.')}</p>
      <Button onClick={onSettings}>{t('Profile settings')}</Button>
    </section>
  }
  return <section className="panel stack">
    <div className="panel-head"><h2>Pangolin</h2>{!id && <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    <p className="muted">{t('Site connectivity, target health and authentication are reported separately.')}</p>
    <Sites id={id}/>
    <Resources id={id} canWrite={canWrite}/>
    <PrivateResources id={id}/>
  </section>
}

function PrivateResources({id}: {id?:string}) {
  const {t} = useLanguage()
  const [page,setPage] = useState(1)
  const load = useCallback(() => pangolinApi.privateResources(id!,page),[id,page])
  const query = useProviderQuery(id?load:undefined)
  const list = id ? query.data : samplePrivateResources
  return <div className="stack">
    <div className="panel-head"><h3>{t('Private resources')}</h3>
      {id && <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button>}</div>
    {typeof list==='string' ? <p role="alert">{t(list)}</p>
      : !list ? <p aria-busy="true">{t('Loading Pangolin resources…')}</p>
      : <>
        {list.items.map(resource => <div className="record" key={resource.siteResourceId}>
          <span className="record-name"><strong>{resource.name}</strong>
            <small>{[resource.mode?.toUpperCase(),resource.siteNames?.filter(Boolean).join(', ')].filter(Boolean).join(' · ') || t('Unknown')}</small></span>
          <span className="tag">{t(resource.enabled===true?'Enabled':resource.enabled===false?'Disabled':'Unknown')}</span>
        </div>)}
        {!list.items.length && <p>{t('No private resources returned.')}</p>}
        <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={setPage}/>
      </>}
  </div>
}

function Sites({id}: {id?:string}) {
  const {t} = useLanguage()
  const [page,setPage] = useState(1)
  const load = useCallback(() => pangolinApi.sites(id!,page),[id,page])
  const query = useProviderQuery(id?load:undefined)
  const list = id ? query.data : sampleSites
  return <div className="stack">
    <div className="panel-head"><h3>{t('Pangolin sites')}</h3>
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {typeof list==='string' ? <p role="alert">{t(list)}</p>
      : !list ? <p aria-busy="true">{t('Loading Pangolin sites…')}</p>
      : <>
        {list.items.map(site=><div className="record" key={site.siteId}><Cable size={16}/><span className="record-name">
          <strong>{site.name}</strong><small>{site.type==='local' ? t('Local site') : site.type ?? t('Unknown')}</small>
        </span><span className="tag">{t(site.type==='local' ? 'No tunnel required' : site.online===true ? 'Online' : site.online===false ? 'Offline' : 'Unknown')}</span></div>)}
        {!list.items.length && <p>{t('No sites returned.')}</p>}
        <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={setPage}/>
      </>}
  </div>
}

function Resources({id,canWrite}: {id?:string;canWrite:boolean}) {
  const {t} = useLanguage()
  const [page,setPage] = useState(1)
  const [selected,setSelected] = useState<number>()
  const [create,setCreate]=useState(false)
  const [notice,setNotice]=useState('')
  const load = useCallback(() => pangolinApi.resources(id!,page),[id,page])
  const query = useProviderQuery(id?load:undefined)
  const list = id ? query.data : sampleResources
  return <div className="stack">
    <div className="panel-head"><h3>{t('Public reverse proxy resources')}</h3>
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {notice && <p role="status">{t(notice)}</p>}
    {canWrite && id && (create ? <CreateResource id={id} onClose={()=>setCreate(false)} onCreated={()=>{
      setCreate(false);setNotice('Pangolin resource created.');setPage(1);query.refresh()
    }}/> : <div className="actions"><Button onClick={()=>{setCreate(true);setNotice('')}}>{t('Create public HTTP resource')}</Button></div>)}
    {typeof list==='string' ? <p role="alert">{t(list)}</p>
      : !list ? <p aria-busy="true">{t('Loading Pangolin resources…')}</p>
      : <>
        {list.items.map(resource=><div key={resource.resourceId}>
          <div className="record"><span className="record-name"><strong>{resource.name}</strong>
            <small>{[resource.fullDomain,resource.mode?.toUpperCase(),t(authLabels[resource.authentication] ?? 'Authentication unknown')].filter(Boolean).join(' · ')}</small>
          </span><span className="tag">{t(resource.enabled===true?'Enabled':resource.enabled===false?'Disabled':'Unknown')}</span>
            <span className="tag">{t(resource.health ?? 'Unknown')}</span>
            <Button aria-expanded={selected===resource.resourceId} onClick={() => setSelected(value=>value===resource.resourceId?undefined:resource.resourceId)}>{t(id?'Public resource details':'Show targets')}</Button></div>
          {selected===resource.resourceId && (id ? <ResourceDetails id={id} resource={resource} canWrite={canWrite} onChanged={removed=>{
            if(removed)setSelected(undefined)
            setNotice(removed?'Pangolin resource removed.':'Pangolin resource updated.');query.refresh()
          }}/> : <Targets resource={resource}/>)}
        </div>)}
        {!list.items.length && <p>{t('No public resources returned.')}</p>}
        <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={next=>{setSelected(undefined);setPage(next)}}/>
      </>}
  </div>
}

function Targets({resource}: {resource:PangolinResource}) {
  const {t}=useLanguage()
  return <div className="stack">{resource.targets ? resource.targets.length ? resource.targets.map(target=><div key={target.targetId} className="record">
    <span className="record-name"><strong>{target.siteName ?? t('Unknown site')}</strong><small>{t('Target port: {port}',{port:target.port ?? t('Unknown')})}</small></span>
    <span className="tag">{t(target.enabled===true?'Enabled':target.enabled===false?'Disabled':'Unknown')}</span>
    <span className="tag">{t(target.hcEnabled===false?'Health check disabled':target.healthStatus ?? 'Unknown')}</span>
  </div>) : <p>{t('No targets returned.')}</p> : <p>{t('This version did not report target details.')}</p>}</div>
}

function CreateResource({id,onClose,onCreated}: {id:string;onClose:()=>void;onCreated:()=>void}) {
  const {t}=useLanguage()
  const load=useCallback(()=>pangolinApi.domains(id),[id])
  const query=useProviderQuery(load)
  const [domainId,setDomainId]=useState('')
  const [change,setChange]=useState<Extract<PublicChange,{operation:'create'}>>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const domains=typeof query.data==='object'?query.data:undefined
  const domain=domains?.find(item=>item.domainId===domainId)
  async function create() {
    if (!change || busy) return
    setBusy(true);setError('')
    try {await pangolinApi.publicChange(id,change);onCreated()}
    catch(problem) {setChange(undefined);setError(errorText(problem));query.refresh()}
    finally {setBusy(false)}
  }
  return <div className="notice stack">
    {error && <p role="alert">{t(error)}</p>}
    {!domains && (typeof query.data==='string' ? <p role="alert">{t(query.data)}</p> : <p aria-busy="true">{t('Loading verified Pangolin domains…')}</p>)}
    {domains?.length===0 && <p>{t('Pangolin did not return any verified domains.')}</p>}
    {!!domains?.length && !change && <form className="actions" onSubmit={event=>{
      event.preventDefault()
      if (!domain) return
      const fields=new FormData(event.currentTarget)
      const name=String(fields.get('name')??'').trim()
      const subdomain=String(fields.get('subdomain')??'').trim().toLowerCase()||null
      if (name) setChange({operation:'create',name,domainId,expectedBase:domain.baseDomain,subdomain})
    }}>
      <label>{t('Resource name')}<input name="name" required maxLength={100}/></label>
      <label>{t('Verified domain')}<select required value={domainId} onChange={event=>setDomainId(event.target.value)}>
        <option value="">{t('Select a domain')}</option>
        {domains.map(item=><option key={item.domainId} value={item.domainId}>{item.baseDomain}</option>)}
      </select></label>
      {(domain?.type==='ns'||domain?.type==='wildcard') && <label>{t('Subdomain (optional)')}<input key={domainId} name="subdomain" placeholder="app" maxLength={63} pattern={'[a-z0-9][a-z0-9\\-]*'}/></label>}
      <Button type="submit" disabled={!domain}>{t('Review new resource')}</Button>
    </form>}
    {change && <p>{t('Create {resource} at {host}? No backend will be attached.',{resource:change.name,host:[change.subdomain,change.expectedBase].filter(Boolean).join('.')})}</p>}
    <div className="actions">
      {change && <Button variant="default" disabled={busy} onClick={()=>void create()}>{t('Confirm resource creation')}</Button>}
      <Button disabled={busy} onClick={change?()=>setChange(undefined):onClose}>{t('Cancel')}</Button>
    </div>
  </div>
}

function ResourceDetails({id,resource,canWrite,onChanged}: {id:string;resource:PangolinResource;canWrite:boolean;onChanged:(removed:boolean)=>void}) {
  const {t}=useLanguage()
  const [page,setPage]=useState(1)
  const load=useCallback(()=>pangolinApi.publicDetail(id,resource.resourceId,page),[id,resource.resourceId,page])
  const query=useProviderQuery(load)
  const detail=typeof query.data==='object'?query.data:undefined
  const [review,setReview]=useState<{operation:'remove'}|{operation:'rename';name:string}|{operation:'setEnabled';enabled:boolean}>()
  const [typed,setTyped]=useState('')
  const [error,setError]=useState('')
  const [busy,setBusy]=useState(false)
  async function change() {
    if (!detail || !review || busy || !canWrite) return
    const target={resource:detail.resourceId,expected:{name:detail.name,fullDomain:detail.fullDomain,mode:detail.mode,enabled:detail.enabled}}
    if (review.operation==='remove'&&(typed!==detail.name||detail.targetCount!==0)) return
    const command:PublicChange=review.operation==='remove'?{...review,...target,confirmName:typed}:{...review,...target}
    setBusy(true);setError('')
    try {await pangolinApi.publicChange(id,command);onChanged(review.operation==='remove');query.refresh()}
    catch(problem) {setError(errorText(problem));query.refresh()}
    finally {setBusy(false);setReview(undefined);setTyped('')}
  }
  return <div className="notice stack">
    {error && <p role="alert">{t(error)}</p>}
    {!detail && (typeof query.data==='string' ? <><p role="alert">{t(query.data)}</p><Targets resource={resource}/><Button onClick={query.refresh}>{t('Retry')}</Button></> : <p aria-busy="true">{t('Loading Pangolin resource details…')}</p>)}
    {detail && <>
      {detail.targetError ? <><p role="alert">{t(detail.targetError.message)}</p><Targets resource={detail}/><Button onClick={query.refresh}>{t('Retry')}</Button></>
        : !review && <Backends id={id} detail={detail} canWrite={canWrite} page={page} onPage={setPage} onChange={query.refresh}/>}
      {canWrite && !review && <>
        <form className="actions" onSubmit={event=>{
          event.preventDefault()
          const name=String(new FormData(event.currentTarget).get('name')??'').trim()
          if (name&&name!==detail.name) {setError('');setReview({operation:'rename',name})}
        }}>
          <label>{t('Resource name')}<input name="name" defaultValue={detail.name} maxLength={100} required/></label>
          <Button type="submit">{t('Review resource rename')}</Button>
        </form>
        <div className="actions">
          {(detail.enabled===true||(detail.enabled===false&&detail.safeToEnable)) && <Button onClick={()=>{setError('');setReview({operation:'setEnabled',enabled:!detail.enabled})}}>{t(detail.enabled?'Pause public resource':'Enable public resource')}</Button>}
          {detail.targetCount===0 && <Button variant="danger" onClick={()=>{setError('');setReview({operation:'remove'})}}>{t('Remove public resource')}</Button>}
        </div>
        {detail.targetCount!==0 && <p className="muted">{t('To remove this resource, Pangolin must confirm it has no targets.')}</p>}
        {detail.enabled===false && !detail.safeToEnable && <p className="muted">{t('Pangolin must report HTTPS and SSO before CFDeck can enable this resource.')}</p>}
      </>}
      {review && <form className="stack" onSubmit={event=>{event.preventDefault();void change()}}>
        {review.operation==='rename' ? <p>{t('Rename {old} to {next}?',{old:detail.name,next:review.name})}</p>
          : review.operation==='setEnabled' ? <p>{t(review.enabled?'Enable Pangolin resource {resource}?':'Pause Pangolin resource {resource}? Requests to it may stop.',{resource:detail.name})}</p> : <>
            <p>{t('Remove Pangolin resource {resource}? Its public hostname will no longer serve this resource.',{resource:detail.name})}</p>
            <label>{t('Type the resource name to confirm.')}<input value={typed} onChange={event=>setTyped(event.target.value)} disabled={busy} required autoComplete="off"/></label>
          </>}
        <div className="actions">
          <Button type="submit" variant={review.operation==='remove'?'danger':'default'} disabled={busy||(review.operation==='remove'&&typed!==detail.name)}>{t('Confirm resource change')}</Button>
          <Button type="button" disabled={busy} onClick={()=>{setReview(undefined);setTyped('')}}>{t('Cancel')}</Button>
        </div>
      </form>}
    </>}
  </div>
}

type TargetReview = {operation:'addTarget';next:TargetState}
  | {operation:'editTarget';target:number;previous:TargetState;next:TargetState}
  | {operation:'removeTarget';target:number;previous:TargetState}

function targetState({siteId,ip,method,port,enabled}: PangolinBackend): TargetState {
  return {siteId,ip,method,port,enabled}
}

function Backends({id,detail,canWrite,page,onPage,onChange}: {
  id:string;detail:PublicDetail;canWrite:boolean;page:number;onPage:(page:number)=>void;onChange:()=>void
}) {
  const {t}=useLanguage()
  const [editor,setEditor]=useState<'create'|PangolinBackend>()
  const [review,setReview]=useState<TargetReview>()
  const [error,setError]=useState('')
  const [busy,setBusy]=useState(false)
  const editable=canWrite&&detail.mode==='http'
  const canEnable=detail.safeToEnable||detail.enabled===false
  async function save() {
    if (!review || busy || !editable) return
    const {resourceId:resource,name,fullDomain,mode,enabled}=detail
    setBusy(true);setError('')
    try {await pangolinApi.publicChange(id,{...review,resource,expected:{name,fullDomain,mode,enabled}});onChange()}
    catch(problem) {setError(errorText(problem));setReview(undefined);setEditor(undefined)}
    finally {setBusy(false)}
  }
  return <section className="stack">
    <h4>{t('Backend targets')}</h4>
    {error && <p role="alert">{t(error)} <Button onClick={onChange}>{t('Refresh')}</Button></p>}
    {detail.backends.length===0 && <p>{t('No targets returned.')}</p>}
    {detail.backends.map(row=><div className="record" key={row.targetId}>
      <span className="record-name"><strong>{row.ip} · {row.port}</strong><small>{[row.siteName??t('Unknown site'),row.method?.toUpperCase()].filter(Boolean).join(' · ')}</small></span>
      <span className="tag">{t(row.enabled?'Enabled':'Disabled')}</span>
      <span className="tag">{t(row.hcEnabled===false?'Health check disabled':row.hcHealth??'Unknown')}</span>
      {editable && !review && !editor && <div className="actions">
        {row.mode==='http' && <Button onClick={()=>{setError('');setEditor(row)}}>{t('Edit target')}</Button>}
        <Button variant="danger" onClick={()=>{setError('');setReview({operation:'removeTarget',target:row.targetId,previous:targetState(row)})}}>{t('Remove target')}</Button>
      </div>}
    </div>)}
    {!review && !editor && <Pagination page={page} total={Math.min(2000,Math.ceil((detail.targetCount??0)/50))} count={detail.backends.length} onPage={onPage}/>}
    {editable && !editor && !review && <div className="actions"><Button onClick={()=>{setError('');setEditor('create')}}>{t('Add target')}</Button></div>}
    {editable&&editor&&!review&&<TargetEditor id={id} current={editor==='create'?undefined:editor} canEnable={canEnable} cancel={()=>setEditor(undefined)} onReview={next=>{
      setReview(editor==='create'?{operation:'addTarget',next}:{operation:'editTarget',target:editor.targetId,previous:targetState(editor),next})
    }}/>}
    {editable&&review&&<div className="notice stack">
      <p>{t(review.operation==='removeTarget'?'Remove the target {host} (port {port})? It will no longer receive traffic.':'Save the backend target {host} (port {port})?',review.operation==='removeTarget'?{host:review.previous.ip,port:review.previous.port}:{host:review.next.ip,port:review.next.port})}</p>
      <div className="actions">
        <Button variant={review.operation==='removeTarget'?'danger':'default'} disabled={busy} onClick={()=>void save()}>{t('Confirm target change')}</Button>
        <Button disabled={busy} onClick={()=>setReview(undefined)}>{t('Cancel')}</Button>
      </div>
    </div>}
  </section>
}

function TargetEditor({id,current,canEnable,cancel,onReview}: {id:string;current?:PangolinBackend;canEnable:boolean;cancel:()=>void;onReview:(state:TargetState)=>void}) {
  const {t}=useLanguage()
  const [sitePage,setSitePage]=useState(1)
  const [site,setSite]=useState(current?.siteId??0)
  const load=useCallback(()=>pangolinApi.sites(id,sitePage),[id,sitePage])
  const query=useProviderQuery(load)
  const sites=typeof query.data==='object'?query.data:undefined
  return <form className="notice stack" onSubmit={event=>{
    event.preventDefault()
    const form=new FormData(event.currentTarget)
    if (!site) return
    onReview({siteId:site,ip:String(form.get('host')??'').trim(),port:Number(form.get('port')),method:String(form.get('method')),enabled:canEnable&&form.has('enabled')})
  }}>
    {typeof query.data==='string'&&<p role="alert">{t(query.data)} <Button type="button" onClick={query.refresh}>{t('Retry')}</Button></p>}
    <label>{t('Pangolin site')}<select required value={site} onChange={event=>setSite(Number(event.target.value))}>
      <option value={0}>{t('Select a site')}</option>
      {site!==0&&!sites?.items.some(item=>item.siteId===site)&&<option value={site}>{(site===current?.siteId?current.siteName:null)??t('Selected site #{site}',{site})}</option>}
      {sites?.items.map(item=><option key={item.siteId} value={item.siteId}>{item.name}</option>)}
    </select></label>
    {sites&&<Pagination page={sitePage} total={sites.totalPages} count={sites.items.length} onPage={setSitePage}/>}
    <div className="actions">
      <label>{t('Backend hostname or IP')}<input name="host" autoComplete="off" required maxLength={253} defaultValue={current?.ip}/></label>
      <label>{t('Port')}<input name="port" type="number" min={1} max={65535} required defaultValue={current?.port??443}/></label>
      <label>{t('Backend protocol')}<select name="method" defaultValue={current?.method??'https'}><option value="https">HTTPS</option><option value="http">HTTP</option><option value="h2c">h2c</option></select></label>
      <label className="actions"><input name="enabled" type="checkbox" defaultChecked={canEnable&&!!current?.enabled} disabled={!canEnable}/>{t('Enable target')}</label>
    </div>
    {!canEnable&&<p>{t('Pangolin must report HTTPS and SSO before CFDeck can enable this target on an active resource.')}</p>}
    <div className="actions"><Button type="submit" disabled={site===0}>{t('Review target change')}</Button><Button type="button" onClick={cancel}>{t('Cancel')}</Button></div>
  </form>
}
