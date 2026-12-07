import { useCallback, useEffect, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { certificateApi, expiry, registrationExpiry, type Registrations, type Ssl } from '../../model/certificates'
import { useProviderQuery } from '../../model/useProviderQuery'
import { errorText } from '../../model/live'
import type { Zone } from '../../model/types'

type Remote<T> = { key: string; data: T } | { key: string; error: string }

export function DomainSsl({ profileId, zone }: {profileId?: string; zone: Zone}) {
  const { t, language } = useLanguage()
  const [edgePage, setEdgePage] = useState(1)
  const [originPage, setOriginPage] = useState(1)
  const [retry, setRetry] = useState(0)
  const [remote, setRemote] = useState<Remote<Ssl>>()
  const key = `${profileId}:${zone.id}:${edgePage}:${originPage}:${retry}`
  const state = !profileId ? { key, data: sampleSsl(zone) }
    : remote?.key === key ? remote : undefined
  useEffect(() => {
    if (!profileId) return
    let current = true
    void certificateApi.ssl(profileId, zone.id, edgePage, originPage).then(
      data => { if (current) setRemote({key, data}) },
      problem => { if (current) setRemote({key, error:errorText(problem)}) },
    )
    return () => { current = false }
  }, [key, profileId, zone.id, edgePage, originPage])
  const data = state && 'data' in state ? state.data : undefined
  const enabled = data?.universal.state === 'available' ? data.universal.result.enabled : undefined
  const date = new Intl.DateTimeFormat(language, {dateStyle:'medium', timeZone:'UTC'})
  return <section className="panel">
    <div className="panel-head"><h2>{t('SSL certificates')}</h2>{profileId ? <Button onClick={() => setRetry(value => value + 1)}>{t('Refresh')}</Button> : <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    {!state && <p aria-busy="true" className="muted">{t('Loading certificates…')}</p>}
    {state && 'error' in state && <p role="alert" className="notice">{t(state.error)}</p>}
    {data && <>
      <div className="record"><strong className="record-name">Universal SSL</strong><span className="tag">{t(enabled == null ? 'Unknown' : enabled ? 'Enabled' : 'Disabled')}</span></div>
      {data.universal.state === 'unavailable' && <p role="alert" className="muted">{t(data.universal.result.message)}</p>}
      <div className="asset-section">
        <h3>{t('Edge certificate packs')}</h3>
        {data.edge.state === 'unavailable' ? <p role="alert" className="muted">{t(data.edge.result.message)}</p>
          : <>
            {!data.edge.result.items.length && <p className="muted">{t('No certificates returned.')}</p>}
            {data.edge.result.items.map(item => {
              const expiration = (item.certificates ?? []).flatMap(certificate=>expiry(certificate.expiresOn) ?? []).sort((a,b)=>a.timestamp-b.timestamp)[0]
              return <div className="record" key={item.id}><span className="record-name">
                <strong>{item.hosts.join(', ') || item.id}</strong><small>{item.type}{item.certificateAuthority ? ' · ' + item.certificateAuthority : ''}</small>
                {expiration && <small>{t('Earliest certificate expiry {date} UTC',{date:date.format(expiration.timestamp)})}</small>}
              </span><span className="tag">{t(item.status)}</span>
                {expiration && expiration.days <= 30 && <span className="tag">{t(expiration.expired ? 'Expired' : 'Expires within 30 days')}</span>}
              </div>
            })}
            <AssetPages page={edgePage} move={setEdgePage} size={data.edge.result.items.length} total={data.edge.result.totalPages}/>
          </>}
      </div>
      <div className="asset-section">
        <h3>Origin CA</h3>
        <p className="muted">{t('Issued certificates only. This does not verify installation on the origin.')}</p>
        {data.origin.state === 'unavailable' ? <p role="alert" className="muted">{t(data.origin.result.message)}</p> : <>
          {!data.origin.result.items.length && <p className="muted">{t('No certificates returned.')}</p>}
          {data.origin.result.items.map((item, index) => {
            const until = expiry(item.expiresOn)
            return <div className="record" key={item.id ?? index}><span className="record-name"><strong>{item.hostnames?.join(', ') || item.id || t('Unknown hostnames')}</strong><small>{item.requestType}</small></span><span className="tag">{until ? t('Expires {date} UTC', {date:date.format(until.timestamp)}) : t('Unknown expiry')}</span></div>
          })}
          <AssetPages page={originPage} move={setOriginPage} size={data.origin.result.items.length} total={data.origin.result.totalPages}/>
        </>}
      </div>
    </>}
  </section>
}

export function RegistrarPanel({ profileId }: { profileId?: string }) {
  const { t, language } = useLanguage()
  const [expanded,setExpanded] = useState('')
  const [near,setNear] = useState(false)
  const [cursors, setCursors] = useState<string[]>([])
  const [remote, setRemote] = useState<Remote<Registrations>>()
  const [retry, setRetry] = useState(0)
  const cursor = cursors[cursors.length - 1]
  const key = `${profileId}:${cursor ?? ''}:${retry}`
  const state = !profileId ? { key, data: sampleRegistrations }
    : remote?.key === key ? remote : undefined
  useEffect(() => {
    if (!profileId) return
    let current = true
    void certificateApi.registrations(profileId, cursor).then(
      data => { if (current) setRemote({key, data}) },
      problem => { if (current) setRemote({key, error:errorText(problem)}) },
    )
    return () => { current = false }
  }, [cursor, key, profileId])
  const data = state && 'data' in state ? state.data : undefined
  const date = new Intl.DateTimeFormat(language, {dateStyle:'medium', timeZone:'UTC'})
  return <section className="panel">
    <div className="panel-head"><h2>Cloudflare Registrar</h2>{profileId ? <Button onClick={() => setRetry(value => value + 1)}>{t('Refresh')}</Button> : <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    <p className="muted">{t('Only domains registered through Cloudflare appear here.')}</p>
    {!state && <p aria-busy="true" className="muted">{t('Loading registrations…')}</p>}
    {state && 'error' in state && <p className="notice" role="alert">{t(state.error)}</p>}
    {data && <>
      <label className="inline-label"><input type="checkbox" checked={near} onChange={event=>{setNear(event.target.checked);setExpanded('')}}/>{t('Only expired or expiring in 30 days on this page')}</label>
      {!data.items.length && <p className="muted">{t('No registrations returned.')}</p>}
      {near && !data.items.some(item=>(registrationExpiry(item)?.days ?? 31) <= 30) && <p className="muted">{t('No matching expirations on this page.')}</p>}
      {data.items.filter(item=>!near || (registrationExpiry(item)?.days ?? 31) <= 30).map(item => {
        const until = registrationExpiry(item)
        return <div key={item.domainName}><div className="record">
          <span className="record-name"><strong>{item.domainName}</strong><small>{until ? t('Expires {date} UTC', {date:date.format(until.timestamp)}) : t('Unknown expiry')}{item.status ? ' · ' + item.status : ''}</small></span>
          {until && <span className="tag">{until.expired ? t('Expired') : t('{days} days remaining', {days:until.days})}</span>}
          {item.autoRenew != null && <span className="tag">{t(item.autoRenew ? 'Auto-renew on' : 'Auto-renew off')}</span>}
          {profileId && <Button aria-expanded={expanded === item.domainName} onClick={()=>setExpanded(value=>value===item.domainName?'':item.domainName)}>{t('Registration details')}</Button>}
        </div>
          {profileId && expanded === item.domainName && <RegistrationDetail profile={profileId} domain={item.domainName}/>}
        </div>
      })}
      {(cursors.length !== 0 || data.cursor) && <div className="actions list-pages">
        <Button disabled={!cursors.length} onClick={() => setCursors(history => history.slice(0, -1))}>{t('Previous')}</Button>
        <span>{t('Page {page}', {page:cursors.length + 1})}</span>
        <Button disabled={!data.cursor || cursors.includes(data.cursor)} onClick={() => { if (data.cursor) setCursors([...cursors, data.cursor]) }}>{t('Next')}</Button>
      </div>}
    </>}
  </section>
}

function RegistrationDetail({profile,domain}: {profile:string;domain:string}) {
  const {t,language}=useLanguage()
  const load=useCallback(()=>certificateApi.registration(profile,domain),[profile,domain])
  const query=useProviderQuery(load)
  const result=query.data
  if (!result) return <p aria-busy="true">{t('Loading registration details…')}</p>
  if (typeof result === 'string') return <p role="alert">{t(result)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
  const created=expiry(result.createdAt)
  return <dl className="notice">
    <dt>{t('Registered on')}</dt><dd>{created ? new Intl.DateTimeFormat(language,{dateStyle:'medium',timeZone:'UTC'}).format(created.timestamp) : t('Unknown')}</dd>
    <dt>{t('Transfer lock')}</dt><dd>{t(result.locked == null ? 'Unknown' : result.locked ? 'Enabled' : 'Disabled')}</dd>
    <dt>{t('Privacy mode')}</dt><dd>{t(result.privacyMode ?? 'Unknown')}</dd>
    <dt>{t('Auto-renew')}</dt><dd>{t(result.autoRenew == null ? 'Unknown' : result.autoRenew ? 'Enabled' : 'Disabled')}</dd>
  </dl>
}

function AssetPages({ page, total, size, move }: { page: number; total: number | null; size: number; move: (page: number) => void }) {
  const { t } = useLanguage()
  const more = total != null ? page < total : size >= 50
  return page > 1 || more ? <div className="actions list-pages">
    <Button disabled={page <= 1} onClick={() => move(page - 1)}>{t('Previous')}</Button>
    <span>{t('Page {page}', {page})}</span>
    <Button disabled={!more || page >= 10000} onClick={() => move(page + 1)}>{t('Next')}</Button>
  </div> : null
}

function sampleSsl(zone: Zone): Ssl {
  return {
    universal: {state:'available', result:{enabled:true}},
    edge: {state:'available', result:{items:[{id:'sample-pack', type:'universal', status:'active', hosts:[zone.name, '*.' + zone.name], certificateAuthority:'Google Trust Services'}], totalPages:1}},
    origin: {state:'available', result:{items:[{id:'sample-ca', hostnames:[zone.name], expiresOn:new Date(Date.now() + 270 * 86400000).toISOString(), requestType:'origin-rsa'}], totalPages:1}},
  }
}

const sampleRegistrations: Registrations = {
  items: [{domainName:'harbor.example', expiresAt:new Date(Date.now() + 32 * 86400000).toISOString(), status:'active', autoRenew:true},
    {domainName:'pinhole.example', expiresAt:null, status:'pending'}],
  cursor:null,
}
