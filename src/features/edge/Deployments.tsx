import { useCallback, useState } from 'react'
import { RotateCcw } from 'lucide-react'
import { Pagination } from '../../components/Pagination'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { useProviderQuery } from '../../model/useProviderQuery'
import { cloudflareCredential, errorText, type Profile } from '../../model/live'
import { dnsApi } from '../../model/dns'
import { deployApi,retryable,samplePages,sampleProjects,sampleWorker,sampleWorkers,stageLabel,type PagesDeployment,type PagesDomainChange,type WorkerDeployment } from '../../model/deployments'

type Workspace = {profile: Profile;onSettings:()=>void} | {demo: PagesDeployment[];onDemoRetry:(next:PagesDeployment)=>void}

export function Deployments(workspace: Workspace) {
  const {t}=useLanguage()
  const profile = 'profile' in workspace ? workspace.profile : undefined
  const needsToken = (title: string) => 'profile' in workspace && <section className="panel stack"><h2>{title}</h2>
    <p>{t('Connect a Cloudflare credential in settings.')}</p><Button onClick={workspace.onSettings}>{t('Profile settings')}</Button>
  </section>
  return <div className="stack">
    {!profile || cloudflareCredential(profile, 'workers') ? <Workers profile={profile}/> : needsToken('Cloudflare Workers')}
    {!profile || cloudflareCredential(profile, 'pages') ? <Pages {...workspace}/> : needsToken('Cloudflare Pages')}
  </div>
}

function Workers({profile}: {profile?:Profile}) {
  const {t}=useLanguage()
  const id=profile?.id
  const canWrite=cloudflareCredential(profile, 'workers')?.allowWrites ?? false
  const [selected,setSelected]=useState('')
  const load=useCallback(()=>deployApi.workers(id!),[id])
  const query=useProviderQuery(id?load:undefined)
  const workers=id?query.data:sampleWorkers
  return <section className="panel stack">
    <div className="panel-head"><h2>Cloudflare Workers</h2>{!id && <span className="eyebrow">{t('SYNTHETIC')}</span>}
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {!workers ? <p aria-busy="true">{t('Loading Workers…')}</p>
      : typeof workers==='string' ? <p role="alert">{t(workers)}</p>
      : <>
        {workers.map(worker=><div key={worker.id}>
          <div className="record">
            <span className="record-name"><strong>{worker.id}</strong>
              <small>{[worker.modifiedOn,worker.lastDeployedFrom].filter(Boolean).join(' · ') || t('Unknown')}</small>
            </span>
            <Button aria-expanded={selected===worker.id} onClick={()=>setSelected(value=>value===worker.id?'':worker.id)}>{t('Worker details')}</Button>
          </div>
          {selected===worker.id && <WorkerDetails key={`${id}:${worker.id}`} id={id} script={worker.id} canWrite={canWrite}/>}
        </div>)}
        {!workers.length && <p>{t('No Workers returned.')}</p>}
      </>}
  </section>
}

function WorkerDetails({id,script,canWrite}: {id?:string;script:string;canWrite:boolean}) {
  const {t,language}=useLanguage()
  const [feedback,setFeedback]=useState<{message:string;ok:boolean}>()
  const load=useCallback(()=>deployApi.worker(id!,script),[id,script])
  const query=useProviderQuery(id?load:undefined)
  const data=id?query.data:sampleWorker
  if (!data) return <p aria-busy="true">{t('Loading Worker details…')}</p>
  if (typeof data==='string') return <div className="notice" role="alert">{t(data)} <Button onClick={query.refresh}>{t('Retry')}</Button></div>
  return <div className="stack">
    {feedback && <p role={feedback.ok?'status':'alert'}>{t(feedback.message)}</p>}
    <h3>{t('Custom domains')}</h3>
    {'Ok' in data.domains ? <>
      {data.domains.Ok.map(domain=><div className="record" key={domain.hostname}>
        <span className="record-name"><strong>{domain.hostname}</strong><small>{t(domain.environment ?? 'Unknown')}</small></span>
        <span className="tag">{t(domain.enabled===true?'Enabled':domain.enabled===false?'Disabled':'Unknown')}</span>
      </div>)}
      {!data.domains.Ok.length && <p>{t('No custom domains returned.')}</p>}
    </> : <p role="alert">{t(data.domains.Err.message)}</p>}
    <h3>{t('Recent deployments')}</h3>
    {'Ok' in data.deployments ? <>
      {data.deployments.Ok.map((deployment,index)=><div className="record" key={deployment.id}>
        <span className="record-name"><strong>{deployment.id}</strong>
          <small>{[deployment.createdOn,deployment.source].filter(Boolean).join(' · ')}</small>
        </span>
        {index===0 && <span className="tag">{t('Serving traffic')}</span>}
        {deployment.versions.map(version=><span className="tag" key={version.versionId}>{version.versionId} · {version.percentage==null ? t('Unknown') :
          new Intl.NumberFormat(language,{style:'percent',maximumFractionDigits:2}).format(version.percentage/100)}</span>)}
      </div>)}
      {!data.deployments.Ok.length && <p>{t('No deployments returned.')}</p>}
    </> : <p role="alert">{t(data.deployments.Err.message)}</p>}
    {id && <WorkerHistory id={id} script={script} canWrite={canWrite}
      deployments={'Ok' in data.deployments ? data.deployments.Ok : []}
      onRollback={result=>{setFeedback(result);query.refresh()}}/>}
  </div>
}

function WorkerHistory({id,script,canWrite,deployments,onRollback}: {
  id:string;script:string;canWrite:boolean;deployments:WorkerDeployment[];onRollback:(result:{message:string;ok:boolean})=>void
}) {
  const {t}=useLanguage()
  const [page,setPage]=useState(1)
  const [zonePage,setZonePage]=useState(1)
  const [zone,setZone]=useState('')
  const [versionId,setVersionId]=useState('')
  const [review,setReview]=useState<{target:string;current:WorkerDeployment}>()
  const [typed,setTyped]=useState('')
  const [busy,setBusy]=useState(false)
  const loadVersions=useCallback(()=>deployApi.versions(id,script,page),[id,script,page])
  const loadZones=useCallback(()=>dnsApi.zones(id,zonePage,'workers'),[id,zonePage])
  const loadRoutes=useCallback(()=>deployApi.workerRoutes(id,script,zone),[id,script,zone])
  const loadBindings=useCallback(()=>deployApi.workerBindings(id,script,versionId),[id,script,versionId])
  const {data:versions}=useProviderQuery(loadVersions)
  const {data:zones}=useProviderQuery(loadZones)
  const {data:routes}=useProviderQuery(zone?loadRoutes:undefined)
  const bindings=useProviderQuery(versionId?loadBindings:undefined)
  const [current,...history]=deployments
  async function rollback() {
    if (busy || !canWrite || !review || typed!==script) return
    setBusy(true)
    let result:{message:string;ok:boolean}
    try {
      await deployApi.workerRollback(id,script,review.target,review.current.id)
      result={message:'Cloudflare now reports 100% traffic to the selected Worker version.',ok:true}
    } catch (problem) {
      result={message:errorText(problem),ok:false}
    }
    setBusy(false);setReview(undefined);setTyped('');onRollback(result)
  }
  return <div className="stack">
    <h3>{t('Version history')}</h3>
    {canWrite && <p className="muted">{t('Rollback is available for versions in recent deployment history.')}</p>}
    {typeof versions==='string' ? <p role="alert">{t(versions)}</p> : versions ? <>
      {versions.map(version=><div className="stack" key={version.id}><div className="record"><span className="record-name">
        <strong>{version.id}</strong><small>{[version.number!=null?'#'+version.number:null,version.metadata?.createdOn,version.metadata?.source].filter(Boolean).join(' · ')}</small>
      </span>
      <Button aria-expanded={versionId===version.id} onClick={()=>setVersionId(value=>value===version.id?'':version.id)} disabled={busy}>{t('Bindings')}</Button>
      {canWrite && current && !current.versions.some(item=>item.versionId===version.id && item.percentage===100)
        && history.some(item=>item.versions.some(allocation=>allocation.versionId===version.id && (allocation.percentage??0)>0)) &&
        <Button disabled={busy||!!review} onClick={()=>setReview({target:version.id,current})}>{t('Review Worker rollback')}</Button>}
      </div>
      {versionId===version.id && <div className="notice stack">
        <p>{t('Only binding names and types are shown. Values are hidden.')}</p>
        {typeof bindings.data==='string' ? <div role="alert">{t(bindings.data)} <Button onClick={bindings.refresh}>{t('Retry')}</Button></div> : bindings.data ? (
          bindings.data.length ? bindings.data.map((item,index)=><div className="record" key={`${item.name}:${item.type}:${index}`}>
            <strong className="record-name">{item.name}</strong> <span className="tag">{item.type}</span>
          </div>) : <p>{t('No bindings reported for this version.')}</p>
        ) : <p aria-busy="true">{t('Loading bindings…')}</p>}
      </div>}
      </div>)}
      {!versions.length && <p>{t('No versions on this page.')}</p>}
      <Pagination page={page} total={null} count={versions.length} pageSize={15} onPage={next=>{if(!review&&!busy){setVersionId('');setPage(next)}}}/>
    </> : <p aria-busy="true">{t('Loading Worker details…')}</p>}
    {review && <form className="notice stack" onSubmit={event=>{event.preventDefault();void rollback()}}>
      <p>{t('Send 100% of traffic for {worker} to the selected version. This affects every route and domain and does not restore stored data.',{worker:script})}</p>
      <span className="record-name"><strong>{review.target}</strong></span>
      <p>{t('Current traffic')}</p>
      {review.current.versions.map(item=><span className="record-name" key={item.versionId}>{item.versionId} · {item.percentage==null?t('Unknown'):`${item.percentage}%`}</span>)}
      <label>{t('Type {worker} to confirm',{worker:script})}<input value={typed} onChange={event=>setTyped(event.target.value)} disabled={busy} autoComplete="off" required/></label>
      <div className="actions">
        <Button type="submit" variant="danger" disabled={busy || typed!==script}>{t('Confirm Worker rollback')}</Button>
        <Button type="button" disabled={busy} onClick={()=>{setReview(undefined);setTyped('')}}>{t('Cancel')}</Button>
      </div>
    </form>}
    <h3>{t('Zone routes')}</h3>
    {typeof zones==='string' ? <p role="alert">{t(zones)}</p> : zones ? <>
      <label className="inline-label">{t('Zone')}<select value={zone} onChange={event=>setZone(event.target.value)}>
        <option value="">{t('Select a zone')}</option>
        {zones.items.map(item=><option key={item.id} value={item.id}>{item.name}</option>)}
      </select></label>
      <Pagination page={zonePage} total={zones.totalPages} count={zones.items.length} onPage={next=>{setZone('');setZonePage(next)}}/>
    </> : <p aria-busy="true">{t('Loading zones…')}</p>}
    {zone && (typeof routes==='string' ? <p role="alert">{t(routes)}</p> : routes ?
      routes.length ? routes.map(route=><div key={route.id} className="record"><strong className="record-name">{route.pattern}</strong></div>)
        : <p>{t('No routes for this Worker in this zone.')}</p>
      : <p aria-busy="true">{t('Loading zone routes…')}</p>)}
  </div>
}

function Pages(workspace: Workspace) {
  const {t}=useLanguage()
  const id='profile' in workspace?workspace.profile.id:undefined
  const [page,setPage]=useState(1)
  const [selected,setSelected]=useState('')
  const load=useCallback(()=>deployApi.projects(id!,page),[id,page])
  const query=useProviderQuery(id?load:undefined)
  const projects='demo' in workspace?sampleProjects(workspace.demo):query.data
  return <section className="panel stack">
    <div className="panel-head"><h2>Cloudflare Pages</h2>{!id && <span className="eyebrow">{t('SYNTHETIC')}</span>}
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {!projects ? <p aria-busy="true">{t('Loading Pages projects…')}</p>
      : typeof projects==='string' ? <p role="alert">{t(projects)}</p>
      : <>
        {projects.items.map(project=><div key={project.name}>
          <div className="record"><span className="record-name"><strong>{project.name}</strong>
            <small>{[project.subdomain,project.productionBranch].filter(Boolean).join(' · ')}</small></span>
            <span className="tag">{t(stageLabel(project.latestDeployment))}</span>
            <Button aria-expanded={selected===project.name} onClick={()=>setSelected(value=>value===project.name?'':project.name)}>{t('Project details')}</Button>
          </div>
          {selected===project.name && <ProjectDetails {...workspace} project={project.name} production={project.canonicalDeployment} refreshProject={query.refresh}/>}
        </div>)}
        {!projects.items.length && <p>{t('No Pages projects returned.')}</p>}
        <Pagination page={page} pageSize={10} total={projects.totalPages} count={projects.items.length} onPage={next=>{setSelected('');setPage(next)}}/>
      </>}
  </section>
}

function ProjectDetails(workspace: Workspace & {project:string;production:PagesDeployment|null;refreshProject:()=>void}) {
  const {t}=useLanguage()
  const {project}=workspace
  const id='profile' in workspace?workspace.profile.id:undefined
  const allowRetry='demo' in workspace || cloudflareCredential(workspace.profile, 'pages')?.allowWrites === true
  const [deploymentPage,setDeploymentPage]=useState(1)
  const [domainPage,setDomainPage]=useState(1)
  const [pending,setPending]=useState<PagesDeployment>()
  const [domainChange,setDomainChange]=useState<PagesDomainChange>()
  const [rollback,setRollback]=useState<PagesDeployment>()
  const [note,setNote]=useState('')
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [receipt,setReceipt]=useState<{original:string;deployment?:PagesDeployment}>()
  const load=useCallback(()=>deployApi.pages(id!,project,deploymentPage,domainPage),[id,project,deploymentPage,domainPage])
  const query=useProviderQuery(id?load:undefined)
  const data='demo' in workspace?samplePages(workspace.demo):query.data
  const locked=busy||!!pending||!!domainChange||!!rollback
  const production = workspace.production
  const canManage = !!id && allowRetry
  async function saveManagement() {
    if (!id || !canManage || busy) return
    setBusy(true);setError('');setNote('')
    try {
      if (domainChange) {
        await deployApi.domainChange(id,project,domainChange)
        setNote('Pages domain change confirmed.')
      } else if (rollback && production) {
        await deployApi.rollback(id,project,rollback.id,production.id)
        setNote('Pages production rollback confirmed.')
        workspace.refreshProject()
      }
    } catch (problem) {
      setError(errorText(problem))
    } finally {setBusy(false);setDomainChange(undefined);setRollback(undefined);query.refresh()}
  }

  async function retry() {
    if (!pending || busy || !allowRetry) return
    setBusy(true);setError('')
    try {
      const next: PagesDeployment = 'demo' in workspace
        ? {...pending,id:crypto.randomUUID(),createdOn:new Date().toISOString(),latestStage:{name:'queued',status:'idle'}}
        : await deployApi.retry(workspace.profile.id,project,pending.id)
      setReceipt({original:pending.id,deployment:next})
      if ('demo' in workspace) workspace.onDemoRetry(next)
    } catch(problem) {
      const kind=typeof problem==='object'&&problem&&'kind' in problem?String(problem.kind):'response'
      if (['network','timeout','upstream','response','response_size'].includes(kind)) {
        setReceipt({original:pending.id})
        setError('Cloudflare did not confirm the retry. Check deployment history before starting again.')
      } else setError(errorText(problem))
    } finally {setBusy(false);setPending(undefined);query.refresh()}
  }

  return <div className="stack">
    <div className="actions"><Button disabled={locked} onClick={query.refresh}>{t('Refresh details')}</Button></div>
    {error && <p role="alert">{t(error)}</p>}
    {note && <p role="status">{t(note)}</p>}
    {receipt?.deployment && <p role="status">{t('Retry accepted for {id}. Check the build status below.',{id:receipt.deployment.id})}</p>}
    {!data ? <p aria-busy="true">{t('Loading Pages details…')}</p>
      : typeof data==='string' ? <p role="alert">{t(data)}</p>
      : <>
        <h3>{t('Custom domains')}</h3>
        {'Ok' in data.domains ? <>
          {data.domains.Ok.items.map(domain=><div className="record" key={domain.name}>
            <span className="record-name"><strong>{domain.name}</strong></span><span className="tag">{t(domain.status ?? 'Unknown')}</span>
            {canManage && <>
              {domain.status !== 'active' && <Button disabled={locked} onClick={()=>setDomainChange({operation:'retryValidation',expected:domain})}>{t('Retry domain validation')}</Button>}
              <Button variant="danger" disabled={locked} onClick={()=>setDomainChange({operation:'detach',expected:domain})}>{t('Detach custom domain')}</Button>
            </>}
          </div>)}
          {!data.domains.Ok.items.length && <p>{t('No custom domains returned.')}</p>}
          {canManage && <form className="actions" onSubmit={event=>{
            event.preventDefault()
            const name=String(new FormData(event.currentTarget).get('hostname')).trim().toLowerCase()
            if (name && !locked) setDomainChange({operation:'attach',name})
          }}>
            <label>{t('Public hostname')}<input name="hostname" placeholder="www.example.com" required maxLength={253} disabled={locked}/></label>
            <Button type="submit" disabled={locked}>{t('Review domain binding')}</Button>
          </form>}
          {domainChange && <div className="notice">
            <p>{t(domainChange.operation === 'attach' ? 'Attach {domain} to {project}? This can affect DNS and public traffic.' : domainChange.operation === 'detach' ? 'Detach {domain} from {project}? This can interrupt public traffic.' : 'Retry validation for {domain}?', {
              domain:domainChange.operation === 'attach' ? domainChange.name : domainChange.expected.name,project,
            })}</p>
            <Button variant={domainChange.operation === 'detach' ? 'danger' : 'default'} disabled={busy} onClick={()=>void saveManagement()}>{t('Confirm')}</Button>
            <Button disabled={busy} onClick={()=>setDomainChange(undefined)}>{t('Cancel')}</Button>
          </div>}
          <Pagination page={domainPage} pageSize={25} total={data.domains.Ok.totalPages} count={data.domains.Ok.items.length}
            onPage={next=>{if(!locked)setDomainPage(next)}}/>
        </> : <p role="alert">{t(data.domains.Err.message)}</p>}
        <h3>{t('Recent deployments')}</h3>
        {'Ok' in data.deployments ? <>
          {data.deployments.Ok.items.map(item=><div className="record" key={item.id}>
            <span className="record-name"><strong>{item.id}</strong><small>
              {[t(item.environment ?? 'Unknown'),t(item.latestStage?.name ?? 'Unknown'),item.createdOn].filter(Boolean).join(' · ')}
            </small></span><span className="tag">{t(stageLabel(item))}</span>
            {allowRetry && retryable(item) && receipt?.original!==item.id &&
              <Button disabled={locked} onClick={()=>{setError('');setPending(item)}}>{t('Retry build')}</Button>}
            {item.id === production?.id && <span className="tag">{t('Current production')}</span>}
            {canManage && production && item.id !== production.id && item.environment === 'production' && !item.isSkipped &&
              item.latestStage?.name === 'deploy' && item.latestStage.status === 'success' &&
              <Button variant="danger" disabled={locked} onClick={()=>setRollback(item)}>{t('Roll back production')}</Button>}

          </div>)}
          {!data.deployments.Ok.items.length && <p>{t('No deployments returned.')}</p>}
          <Pagination page={deploymentPage} pageSize={10} total={data.deployments.Ok.totalPages} count={data.deployments.Ok.items.length}
            onPage={next=>{if(!locked)setDeploymentPage(next)}}/>
        </> : <p role="alert">{t(data.deployments.Err.message)}</p>}
      </>}
    {rollback && production && <div className="notice">
      <p>{t('Switch production for {project} from {current} to {target}? This changes the version served to visitors.',{project,current:production.id,target:rollback.id})}</p>
      <Button variant="danger" disabled={busy} onClick={()=>void saveManagement()}>{t('Confirm')}</Button>
      <Button disabled={busy} onClick={()=>setRollback(undefined)}>{t('Cancel')}</Button>
    </div>}
    {pending && <div className="notice">
      <span>{t('Retry deployment {id} for {project} ({environment})?',{id:pending.id,project,environment:t(pending.environment ?? 'Unknown')})}</span>
      <Button variant="default" disabled={busy} onClick={()=>void retry()}>{t('Confirm')}</Button>
      <Button disabled={busy} onClick={()=>setPending(undefined)}>{t('Cancel')}</Button>
    </div>}
  </div>
}
