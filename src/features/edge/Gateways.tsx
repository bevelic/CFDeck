import { useCallback, useState } from 'react'
import { RefreshCw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { useProviderQuery } from '../../model/useProviderQuery'
import { gatewayApi, sampleGatewayAnalytics, sampleGatewayLogs, sampleGatewayRoutes, sampleGateways, summarizeGatewayLogs, type AnalyticsRange, type Gateway } from '../../model/gateway'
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
        ? t('{count} requests / {seconds}s', { count: gateway.rateLimitingLimit, seconds: gateway.rateLimitingInterval }) : '—'}</span>
    </div>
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
        {routeData.items.map(route => <div className="record" key={route.id}>
          <span className="record-name"><strong>{route.name}</strong>
            <small className="mono">{route.deployment ? t('Deployed version {version}', { version: route.deployment.versionId }) : t('No deployment reported')}</small>
            {route.elements.filter(step => step.type === 'model' && step.properties?.provider).map((step, index) => <small className="mono" key={index}>
              {step.properties?.provider} / {step.properties?.model ?? '—'}{step.outputs.fallback ? ' · ' + t('Fallback configured') : ''}
            </small>)}
          </span>
        </div>)}
        <Pagination page={routePage} total={routeData.totalPages} count={routeData.items.length} pageSize={25} onPage={setRoutePage}/>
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
