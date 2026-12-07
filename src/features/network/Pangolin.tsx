import { useCallback, useState } from 'react'
import { Cable, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import type { Profile } from '../../model/live'
import { pangolinApi,samplePrivateResources,sampleResources,sampleSites } from '../../model/pangolin'
import { useProviderQuery } from '../../model/useProviderQuery'
import { Pagination } from '../../components/Pagination'

const authLabels: Record<string,string> = {
  protected:'Authentication configured',not_protected:'No authentication configured',
  transport_only:'Application authentication not applicable',unknown:'Authentication unknown',
}

export function Pangolin({profile,onSettings}: {profile?:Profile;onSettings?:()=>void}) {
  const {t} = useLanguage()
  const id = profile?.id
  if (profile && !profile.credentials.some(item=>item.provider==='pangolin')) {
    return <section className="panel stack"><h2>Pangolin</h2>
      <p>{t('Connect a Pangolin organization in settings.')}</p>
      <Button onClick={onSettings}>{t('Profile settings')}</Button>
    </section>
  }
  return <section className="panel stack">
    <div className="panel-head"><h2>Pangolin</h2>{!id && <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    <p className="muted">{t('Site connectivity, target health and authentication are reported separately. Change settings in your Pangolin dashboard.')}</p>
    <Sites id={id}/>
    <Resources id={id}/>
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

function Resources({id}: {id?:string}) {
  const {t} = useLanguage()
  const [page,setPage] = useState(1)
  const [selected,setSelected] = useState<number>()
  const load = useCallback(() => pangolinApi.resources(id!,page),[id,page])
  const query = useProviderQuery(id?load:undefined)
  const list = id ? query.data : sampleResources
  return <div className="stack">
    <div className="panel-head"><h3>{t('Public reverse proxy resources')}</h3>
      <Button onClick={query.refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {typeof list==='string' ? <p role="alert">{t(list)}</p>
      : !list ? <p aria-busy="true">{t('Loading Pangolin resources…')}</p>
      : <>
        {list.items.map(resource=><div key={resource.resourceId}>
          <div className="record"><span className="record-name"><strong>{resource.name}</strong>
            <small>{[resource.fullDomain,resource.mode?.toUpperCase(),t(authLabels[resource.authentication] ?? 'Authentication unknown')].filter(Boolean).join(' · ')}</small>
          </span><span className="tag">{t(resource.enabled===true?'Enabled':resource.enabled===false?'Disabled':'Unknown')}</span>
            <span className="tag">{t(resource.health ?? 'Unknown')}</span>
            <Button aria-expanded={selected===resource.resourceId} onClick={() => setSelected(value=>value===resource.resourceId?undefined:resource.resourceId)}>{t('Show targets')}</Button></div>
          {selected===resource.resourceId && <div className="stack">
            {resource.targets ? resource.targets.length ? resource.targets.map(target=><div key={target.targetId} className="record">
              <span className="record-name"><strong>{target.siteName ?? t('Unknown site')}</strong><small>{t('Target port: {port}',{port:target.port ?? t('Unknown')})}</small></span>
              <span className="tag">{t(target.enabled===true?'Enabled':target.enabled===false?'Disabled':'Unknown')}</span>
              <span className="tag">{t(target.hcEnabled===false?'Health check disabled':target.healthStatus ?? 'Unknown')}</span>
            </div>) : <p>{t('No targets returned.')}</p> : <p>{t('This version did not report target details.')}</p>}
          </div>}
        </div>)}
        {!list.items.length && <p>{t('No public resources returned.')}</p>}
        <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={next=>{setSelected(undefined);setPage(next)}}/>
      </>}
  </div>
}
