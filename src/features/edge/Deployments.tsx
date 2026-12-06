import { useCallback, useState } from 'react'
import { RotateCcw } from 'lucide-react'
import { Pagination } from '../../components/Pagination'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { useProviderQuery } from '../../model/useProviderQuery'
import { errorText, type Profile } from '../../model/live'
import { deployApi,retryable,samplePages,sampleProjects,sampleWorker,sampleWorkers,stageLabel,type PagesDeployment } from '../../model/deployments'

type Workspace = {profile: Profile;onSettings:()=>void} | {demo: PagesDeployment[];onDemoRetry:(next:PagesDeployment)=>void}

export function Deployments(workspace: Workspace) {
  const {t}=useLanguage()
  if ('profile' in workspace && !workspace.profile.credentials.some(item=>item.provider==='cloudflare')) {
    return <section className="panel stack"><h2>{t('Deployments')}</h2>
      <p>{t('Connect a Cloudflare credential in settings.')}</p><Button onClick={workspace.onSettings}>{t('Profile settings')}</Button>
    </section>
  }
  return <div className="stack">
    <Workers id={'profile' in workspace ? workspace.profile.id : undefined}/>
    <Pages {...workspace}/>
  </div>
}

function Workers({id}: {id?:string}) {
  const {t}=useLanguage()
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
          {selected===worker.id && <WorkerDetails id={id} script={worker.id}/>}
        </div>)}
        {!workers.length && <p>{t('No Workers returned.')}</p>}
      </>}
  </section>
}

function WorkerDetails({id,script}: {id?:string;script:string}) {
  const {t,language}=useLanguage()
  const load=useCallback(()=>deployApi.worker(id!,script),[id,script])
  const query=useProviderQuery(id?load:undefined)
  const data=id?query.data:sampleWorker
  if (!data) return <p aria-busy="true">{t('Loading Worker details…')}</p>
  if (typeof data==='string') return <div className="notice" role="alert">{t(data)} <Button onClick={query.refresh}>{t('Retry')}</Button></div>
  return <div className="stack">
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
          {selected===project.name && <ProjectDetails {...workspace} project={project.name}/>}
        </div>)}
        {!projects.items.length && <p>{t('No Pages projects returned.')}</p>}
        <Pagination page={page} pageSize={10} total={projects.totalPages} count={projects.items.length} onPage={next=>{setSelected('');setPage(next)}}/>
      </>}
  </section>
}

function ProjectDetails(workspace: Workspace & {project:string}) {
  const {t}=useLanguage()
  const {project}=workspace
  const id='profile' in workspace?workspace.profile.id:undefined
  const allowRetry='demo' in workspace || workspace.profile.credentials.some(item=>item.provider==='cloudflare' && item.allowWrites)
  const [deploymentPage,setDeploymentPage]=useState(1)
  const [domainPage,setDomainPage]=useState(1)
  const [pending,setPending]=useState<PagesDeployment>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [receipt,setReceipt]=useState<{original:string;deployment?:PagesDeployment}>()
  const load=useCallback(()=>deployApi.pages(id!,project,deploymentPage,domainPage),[id,project,deploymentPage,domainPage])
  const query=useProviderQuery(id?load:undefined)
  const data='demo' in workspace?samplePages(workspace.demo):query.data
  const locked=busy||!!pending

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
    {receipt?.deployment && <p role="status">{t('Retry accepted for {id}. Check the build status below.',{id:receipt.deployment.id})}</p>}
    {!data ? <p aria-busy="true">{t('Loading Pages details…')}</p>
      : typeof data==='string' ? <p role="alert">{t(data)}</p>
      : <>
        <h3>{t('Custom domains')}</h3>
        {'Ok' in data.domains ? <>
          {data.domains.Ok.items.map(domain=><div className="record" key={domain.name}>
            <span className="record-name"><strong>{domain.name}</strong></span><span className="tag">{t(domain.status ?? 'Unknown')}</span>
          </div>)}
          {!data.domains.Ok.items.length && <p>{t('No custom domains returned.')}</p>}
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
          </div>)}
          {!data.deployments.Ok.items.length && <p>{t('No deployments returned.')}</p>}
          <Pagination page={deploymentPage} pageSize={10} total={data.deployments.Ok.totalPages} count={data.deployments.Ok.items.length}
            onPage={next=>{if(!locked)setDeploymentPage(next)}}/>
        </> : <p role="alert">{t(data.deployments.Err.message)}</p>}
      </>}
    {pending && <div className="notice">
      <span>{t('Retry deployment {id} for {project} ({environment})?',{id:pending.id,project,environment:t(pending.environment ?? 'Unknown')})}</span>
      <Button variant="default" disabled={busy} onClick={()=>void retry()}>{t('Confirm')}</Button>
      <Button disabled={busy} onClick={()=>setPending(undefined)}>{t('Cancel')}</Button>
    </div>}
  </div>
}
