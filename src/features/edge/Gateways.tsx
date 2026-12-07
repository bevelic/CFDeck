import { useCallback, useState } from 'react'
import { RefreshCw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { useProviderQuery } from '../../model/useProviderQuery'
import { gatewayApi, sampleGatewayAnalytics, sampleGatewayLogs, sampleGatewayRoutes, sampleGateways, summarizeGatewayLogs, type AnalyticsRange, type Gateway, type HistoryKind, type RouteDeployment } from '../../model/gateway'
import type { Profile } from '../../model/live'

export function Gateways({ profile, onSettings }: { profile?: Profile; onSettings?: () => void }) {
  const { t } = useLanguage()
  const [page, setPage] = useState(1)
  const [selected, setSelected] = useState('')
  const id = profile?.id
  const cloudflare = profile?.credentials.some(item => item.provider === 'cloudflare') ?? false
  const load = useCallback(() => gatewayApi.list(id ?? '', page), [id, page])
  const query = useProviderQuery(cloudflare ? load : undefined)
  if (profile && !cloudflare) return <section className="panel">
    <div className="panel-head"><h2>AI Gateway</h2><Button onClick={onSettings}>{t('Profile settings')}</Button></div>
    <p className="muted">{t('Connect a Cloudflare credential in settings.')}</p>
  </section>
  const gate = profile ? query.data : sampleGateways
  const current = gate && typeof gate !== 'string' ? gate.items.find(item => item.id === selected) ?? gate.items[0] : undefined
  return <section className="panel" aria-labelledby="gateway-title">
    <div className="panel-head">
      <h2 id="gateway-title">AI Gateway</h2>
      {profile ? <Button aria-label={t('Refresh gateways')} onClick={query.refresh}><RefreshCw size={15}/>{t('Refresh')}</Button>
        : <span className="eyebrow">{t('SYNTHETIC')}</span>}
    </div>
    {gate === undefined ? <p className="muted" aria-busy="true">{t('Loading gateways…')}</p>
      : typeof gate === 'string' ? <p className="notice" role="alert">{t(gate)}</p>
      : <>
        {gate.items.length > 0 ? <div className="field">
          <label htmlFor="gateway-id">{t('Gateway')}</label>
          <select id="gateway-id" value={current?.id ?? ''} onChange={event => setSelected(event.target.value)}>
            {gate.items.map(item => <option key={item.id} value={item.id}>{item.id}</option>)}
          </select>
        </div> : <p className="muted">{t('No gateways on this page.')}</p>}
        <Pagination page={page} total={gate.totalPages} count={gate.items.length} pageSize={25} onPage={next => { setSelected(''); setPage(next) }}/>
      </>}
    {current && <GatewayDetail key={current.id} gateway={current} profileId={id}/>}
  </section>
}

function GatewayDetail({ gateway, profileId }: { gateway: Gateway; profileId?: string }) {
  const { t, language } = useLanguage()
  const [logPage, setLogPage] = useState(1)
  const [routePage, setRoutePage] = useState(1)
  const [opened,setOpened]=useState<string>()
  const [range, setRange] = useState<AnalyticsRange>('today')
  const gatewayId = gateway.id
  const loadAnalytics = useCallback(() => gatewayApi.analytics(profileId ?? '', gatewayId, range), [profileId, gatewayId, range])
  const loadLogs = useCallback(() => gatewayApi.logs(profileId ?? '', gatewayId, logPage), [profileId, gatewayId, logPage])
  const loadRoutes = useCallback(() => gatewayApi.routes(profileId ?? '', gatewayId, routePage), [profileId, gatewayId, routePage])
  const analytics = useProviderQuery(profileId ? loadAnalytics : undefined)
  const logs = useProviderQuery(profileId ? loadLogs : undefined)
  const routes = useProviderQuery(profileId ? loadRoutes : undefined)
  const totals = profileId ? analytics.data : gatewayId === 'harbor-ai' && range === 'today' ? sampleGatewayAnalytics : null
  const logData = profileId ? logs.data : gatewayId === 'harbor-ai' ? sampleGatewayLogs : { items: [], totalPages: 1, truncated: false }
  const routeData = profileId ? routes.data : gatewayId === 'harbor-ai' ? sampleGatewayRoutes : { items: [], totalPages: 1 }
  const number = new Intl.NumberFormat(language)
  const percent = new Intl.NumberFormat(language, { style: 'percent', maximumFractionDigits: 1 })
  const timestamp = new Intl.DateTimeFormat(language, { timeStyle: 'medium', timeZone: 'UTC' })

  return <>
    {profileId && <label className="inline-label">{t('Analytics time range')}<select value={range} onChange={event=>{
      const option=event.target.value
      setRange(option==='last7Days'||option==='last30Days'?option:'today')
    }}>
      <option value="today">{t('Today · UTC')}</option>
      <option value="last7Days">{t('Last 7 days')}</option>
      <option value="last30Days">{t('Last 30 days')}</option>
    </select></label>}
    <div className="record">
      <span className="record-name"><strong>{t(range==='today'?'Requests today · UTC':'Requests in selected range')}</strong><small>{t('Cloudflare GraphQL · sampled analytics')}</small></span>
      {totals === undefined ? <span className="muted" aria-busy="true">…</span>
        : typeof totals === 'string' ? <small role="status">{t(totals)}</small>
        : <strong className="mono">{totals === null ? '—' : number.format(totals.requests)}</strong>}
      {profileId && <Button onClick={analytics.refresh} aria-label={t('Refresh gateway analytics')}><RefreshCw size={14}/></Button>}
    </div>
    {totals && typeof totals === 'object' && <div className="record">
      <span className="record-name"><strong>{t('Gateway cache hit')} · {totals.hitRate === null ? '—' : percent.format(totals.hitRate)}</strong>
        <small>{t(range==='today'?'Today UTC · Cloudflare analytics may lag':'Cloudflare analytics may lag')}</small>
      </span>
      <span className="record-name"><strong>{t(range==='today'?'Tokens today · UTC':'Tokens in selected range')} · {totals.tokens === null ? '—' : number.format(totals.tokens)}</strong></span>
    </div>}
    <div className="record">
      <span className="record-name"><strong>{t('Gateway rate limit')}</strong><small>{t(gateway.collectLogs === true ? 'Default log collection enabled' : gateway.collectLogs === false ? 'Default log collection disabled' : 'Log collection not reported')}</small></span>
      <span className="mono">{gateway.rateLimitingLimit && gateway.rateLimitingInterval
        ? t('{count} requests / {seconds}s', { count: gateway.rateLimitingLimit, seconds: gateway.rateLimitingInterval }) : '—'}
        {gateway.rateLimitingTechnique && ' · '+t(gateway.rateLimitingTechnique)}</span>
    </div>
    <div className="record">
      <span className="record-name"><strong>{t('Default cache TTL')}</strong>
        <small>{t(gateway.cacheInvalidateOnUpdate===true?'Cache invalidation on update enabled':gateway.cacheInvalidateOnUpdate===false?'Cache invalidation on update disabled':'Cache invalidation not reported')}</small></span>
      <span className="mono">{gateway.cacheTtl==null?'—':t('{seconds} seconds',{seconds:number.format(gateway.cacheTtl)})}</span>
    </div>
    {(gateway.retryMaxAttempts!=null||gateway.retryDelay!=null||gateway.retryBackoff) && <div className="record">
      <span className="record-name"><strong>{t('Default retry policy')}</strong><small>{gateway.retryBackoff?t(gateway.retryBackoff):'—'}</small></span>
      <span>{gateway.retryMaxAttempts==null?'—':t('{count} attempts',{count:number.format(gateway.retryMaxAttempts)})}
        {gateway.retryDelay==null?'':' · '+number.format(gateway.retryDelay)+' ms'}</span>
    </div>}
    <div className="panel-head"><h3>{t('Legacy log metadata')}</h3>
      {profileId && <Button onClick={logs.refresh} aria-label={t('Refresh gateway logs')}><RefreshCw size={14}/>{t('Refresh')}</Button>}
    </div>
    <p className="muted">{t('Sample from this page, today UTC. Cloudflare may store newer gateway logs in Workers Logs. CFDeck does not fetch prompt or response bodies.')}</p>
    {logData === undefined ? <p className="muted" aria-busy="true">{t('Loading gateway logs…')}</p>
      : typeof logData === 'string' ? <p className="notice" role="alert">{t(logData)} {t('Check Workers Logs in the Cloudflare dashboard if Legacy Logs is unavailable.')}</p>
      : <>
        {logData.truncated && <p className="notice">{t('Cloudflare reports a truncated result.')}</p>}
        <LogSummary logs={logData.items}/>
        {!logData.items.length && <p className="muted">{t('No retained logs were returned for this page.')}</p>}
        {logData.items.map(log => <div className="record" key={log.id}>
          <span className="record-name"><strong>{log.model ?? '—'}</strong><small className="mono">{log.provider ?? '—'} · {timestamp.format(new Date(log.createdAt))} UTC{log.step !== null ? ' · ' + t('Route step {step}', { step: log.step }) : ''}</small></span>
          <span className="mono">{log.cached === null ? '—' : t(log.cached ? 'Cache hit' : 'Cache miss')} · {log.duration == null ? '—' : number.format(log.duration) + ' ms'}</span>
          <small className={log.statusCode && log.statusCode >= 400 ? 'badge warn' : 'badge'}>{log.statusCode === 429 ? t('429 · Rate limited') : log.statusCode ?? '—'}</small>
        </div>)}
        <Pagination page={logPage} total={logPage === 50 ? 50 : logData.totalPages} count={logData.items.length} pageSize={20} onPage={setLogPage}/>
      </>}
    <div className="panel-head"><h3>{t('Dynamic routes')}</h3>
      {profileId && <Button onClick={routes.refresh} aria-label={t('Refresh dynamic routes')}><RefreshCw size={14}/>{t('Refresh')}</Button>}
    </div>
    <p className="muted">{t('Configured fallback branches and observed route steps do not indicate current provider uptime.')}</p>
    {routeData === undefined ? <p className="muted" aria-busy="true">{t('Loading dynamic routes…')}</p>
      : typeof routeData === 'string' ? <p className="notice" role="alert">{t(routeData)}</p>
      : <>
        {!routeData.items.length && <p className="muted">{t('No routes on this page.')}</p>}
        {routeData.items.map(route => <div className="stack" key={route.id}>
          <div className="record"><span className="record-name"><strong>{route.name}</strong>
            <small className="mono">{route.deployment ? t('Deployed version {version}', { version: route.deployment.versionId }) : t('No deployment reported')}</small>
            {route.elements.filter(step => step.type === 'model' && step.properties?.provider).map((step, index) => {
              const fallback=step.outputs.fallback
              const next=fallback&&route.elements.find(item=>item.id===fallback.elementId)?.properties
              return <small className="mono" key={step.id??index}>
                {step.properties?.provider} / {step.properties?.model ?? '—'}{next?.provider?' · '+t('Falls back to {provider} / {model}',{provider:next.provider,model:next.model??'—'}):fallback?' · '+t('Fallback configured'):''}
              </small>
            })}
          </span>
          <Button aria-expanded={opened===route.id} onClick={()=>setOpened(value=>value===route.id?undefined:route.id)}>{t('Route history')}</Button></div>
          {opened===route.id&&<RouteHistory profileId={profileId} gateway={gatewayId} route={route.id} deployment={route.deployment}/>}
        </div>)}
        <Pagination page={routePage} total={routeData.totalPages} count={routeData.items.length} pageSize={25} onPage={page=>{setOpened(undefined);setRoutePage(page)}}/>
      </>}
  </>

  function LogSummary({ logs }: { logs: Parameters<typeof summarizeGatewayLogs>[0] }) {
    const sample = summarizeGatewayLogs(logs)
    return <div className="record">
      <span className="record-name"><strong>{t('Sample cache hit')} · {sample.hitRate === null ? '—' : percent.format(sample.hitRate)}</strong>
        <small>{t('{included} of {total} rows report cache state', { included: sample.cacheCoverage, total: logs.length })}</small></span>
      <span className="record-name"><strong>{t('Sample tokens')} · {sample.tokens === null ? '—' : number.format(sample.tokens)}</strong>
        <small>{t('{included} of {total} rows report both token counts', { included: sample.tokenCoverage, total: logs.length })}</small></span>
    </div>
  }
}


function RouteHistory({profileId,gateway,route,deployment}: {profileId?:string;gateway:string;route:string;deployment:RouteDeployment|null}) {
  const {t,language}=useLanguage()
  const [kind,setKind]=useState<HistoryKind>('versions')
  const [page,setPage]=useState(1)
  const load=useCallback(()=>gatewayApi.history(profileId!,gateway,route,kind,page),[profileId,gateway,route,kind,page])
  const query=useProviderQuery(profileId?load:undefined)
  const data=profileId?query.data:kind==='versions'?{kind:'versions' as const,items:[{versionId:'sample-v4',createdAt:null,active:true,isValid:true}]}
    :{kind:'deployments' as const,items:deployment?[deployment]:[]}
  const dates=new Intl.DateTimeFormat(language,{dateStyle:'medium',timeStyle:'short',timeZone:'UTC'})
  function date(raw?:string|null){const when=raw?new Date(raw):null;return when&&!Number.isNaN(when.getTime())?dates.format(when)+' UTC':'—'}
  return <div className="notice stack">
    <div className="actions">
      {(['versions','deployments'] as const).map(tab=><Button key={tab} aria-pressed={kind===tab} onClick={()=>{setKind(tab);setPage(1)}}>{t(tab==='versions'?'Route versions':'Route deployments')}</Button>)}
      {profileId&&<Button onClick={query.refresh}>{t('Refresh')}</Button>}
    </div>
    {typeof data==='string'?<p role="alert">{t(data)}</p>:!data?<p aria-busy="true">{t('Loading route history…')}</p>
      :<>
        {!data.items.length&&<p>{t('No route history on this page.')}</p>}
        {data.kind==='versions'?data.items.map(item=><div className="record" key={item.versionId}>
          <span className="record-name"><strong>{item.versionId}</strong><small>{date(item.createdAt)}</small></span>
          <span className="tag">{t(item.active===true?'Active version':item.active===false?'Inactive version':'Active state unknown')}</span>
          {item.isValid===false&&<span className="tag">{t('Invalid configuration')}</span>}
        </div>):data.items.map(item=><div className="record" key={item.deploymentId??item.versionId}>
          <span className="record-name"><strong>{item.versionId}</strong><small>{item.deploymentId??'—'} · {date(item.createdAt)}</small></span>
          {item.deploymentId&&item.deploymentId===deployment?.deploymentId&&<span className="tag">{t('Current route deployment')}</span>}
        </div>)}
        <Pagination page={page} total={page===2000?2000:null} count={data.items.length} pageSize={25} onPage={setPage}/>
      </>}
  </div>
}
