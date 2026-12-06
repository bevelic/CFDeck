import { useCallback, useEffect, useState } from 'react'
import { Activity, ArrowRight, Box, Cable, Cloud, Globe2, RefreshCw, Sparkles, type LucideIcon } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { certificateApi } from '../../model/certificates'
import { gatewayApi, summarizeGatewayLogs } from '../../model/gateway'
import type { Profile } from '../../model/live'
import { boundedPages, nextRegistration, onlineCounts, overviewApi } from '../../model/overview'
import { pangolinApi } from '../../model/pangolin'
import { tailnetApi, type TailnetProvider } from '../../model/tailnet'
import type { Page } from '../../model/types'
import { useProviderQuery } from '../../model/useProviderQuery'
import { freeDailyNeurons, localNeuronStore, neuronSnapshot, utcDay } from '../../model/workersAi'
import { trustApi } from '../../model/zeroTrust'

type Open = (page: Page) => void

function Metric({ title, icon: Icon, value, note, details, navigate, loading, failed }: {
  title: string; icon: LucideIcon; value: string; note: string; details?: string; navigate: () => void; loading?: boolean; failed?: boolean
}) {
  const { t } = useLanguage()
  return <button type="button" className="metric" onClick={navigate} aria-busy={loading || undefined}>
    <span className="metric-top"><Icon size={17}/>{t(title)}<ArrowRight size={15} className="metric-arrow"/></span>
    <span className={loading ? 'metric-value metric-loading' : 'metric-value'}>{value}</span>
    {details && <span className="metric-detail">{details}</span>}
    <small className={failed ? 'metric-note metric-error' : 'metric-note'}>{t(note)}</small>
  </button>
}

export function LiveOverview({ profile, onNavigate }: { profile: Profile; onNavigate: Open }) {
  const { t } = useLanguage()
  const [revision, setRevision] = useState(0)
  return <section className="stack" aria-label={t('Overview')}>
    <div className="actions overview-toolbar"><span className="muted">{t('Current profile · provider data')}</span>
      <Button onClick={() => setRevision(value => value + 1)}><RefreshCw size={15}/>{t('Refresh overview')}</Button></div>
    <OverviewCards key={revision} profile={profile} onNavigate={onNavigate}/>
  </section>
}

function OverviewCards({ profile, onNavigate }: { profile: Profile; onNavigate: Open }) {
  const { t, language } = useLanguage()
  const id = profile.id
  const cloudflare = profile.credentials.find(item => item.provider === 'cloudflare')
  const tailscale = profile.credentials.some(item => item.provider === 'tailscale')
  const headscale = profile.credentials.some(item => item.provider === 'headscale')
  const pangolin = profile.credentials.some(item => item.provider === 'pangolin')
  const r2 = profile.credentials.find(item => item.provider === 'r2')
  const r2Enabled = Boolean(r2?.bucket && cloudflare?.resource === r2.resource)
  const number = new Intl.NumberFormat(language)
  const count = (value: number | null) => value === null ? '—' : number.format(value)
  const runExpiry = useCallback(async () => {
    const first = await certificateApi.registrations(id)
    return { next: nextRegistration(first.items, Date.now()), partial: !!first.cursor }
  }, [id])
  const runCloudflare = useCallback(async () => {
    const feed = await boundedPages(page => trustApi.tunnels(id, page), 50)
    return {
      partial: feed.partial, healthy: feed.items.filter(value => value.status === 'healthy').length,
      degraded: feed.items.filter(value => value.status === 'degraded').length,
      total: feed.items.length,
    }
  }, [id])
  const runPangolin = useCallback(async () => {
    const feed = await boundedPages(page => pangolinApi.sites(id, page), 50)
    return { ...onlineCounts(feed.items.map(value => value.online)), partial: feed.partial }
  }, [id])
  const runStorage = useCallback(() => overviewApi.storage(id), [id])
  const domain = useProviderQuery(cloudflare ? runExpiry : undefined).data
  const tunnels = useProviderQuery(cloudflare ? runCloudflare : undefined).data
  const sites = useProviderQuery(pangolin ? runPangolin : undefined).data
  const storage = useProviderQuery(r2Enabled ? runStorage : undefined).data
  const [day, setDay] = useState(utcDay)
  useEffect(() => {
    const interval = window.setInterval(() => setDay(utcDay()), 30000)
    return () => window.clearInterval(interval)
  }, [])
  const neurons = cloudflare ? neuronSnapshot(localNeuronStore(), id, day) : undefined
  const open = (page: Page) => () => onNavigate(page)
  const domainLabel = t('Cloudflare Registrar')
  const domainError = typeof domain === 'string' ? domain : undefined
  const domainData = typeof domain === 'object' ? domain : undefined
  const domainMessage = !cloudflare ? 'Connect a Cloudflare credential in settings.' : domainError ?? (
    domainData?.next ? (domainData.partial ? 'First Registrar page; more domains exist.' : domainLabel) : domainData ? 'No expiry date on this Registrar page.' : domainLabel
  )
  const cfError = typeof tunnels === 'string' ? tunnels : undefined
  const cfData = typeof tunnels === 'object' ? tunnels : undefined
  const siteError = typeof sites === 'string' ? sites : undefined
  const siteData = typeof sites === 'object' ? sites : undefined
  const r2Data = storage && typeof storage === 'object' ? storage : undefined
  const r2Error = typeof storage === 'string' ? storage : undefined
  const b = r2Data?.payloadBytes
  const storageValue = b == null ? '—' : formatBytes(b, number)

  return <div className="metrics">
    <Metric title="Next domain expiry" icon={Globe2} value={domainData?.next
      ? (domainData.next.expired ? t('Expired') : t('{count} days', { count: domainData.next.days })) : '—'}
      note={domainMessage} details={domainData?.next?.domain} loading={Boolean(cloudflare) && domain === undefined} failed={!!domainError}
      navigate={open(cloudflare ? 'domains' : 'settings')}/>
    {(tailscale || !headscale) && <TailnetMetric id={id} provider="tailscale" enabled={tailscale} navigate={open(tailscale ? 'network' : 'settings')}/>}
    {headscale && <TailnetMetric id={id} provider="headscale" enabled navigate={open('network')}/>}
    <Metric title="Cloudflare tunnels" icon={Cable} value={cfData ? number.format(cfData.healthy) + ' / ' + number.format(cfData.total) : '—'}
      details={cfData ? t('{count} degraded', { count: cfData.degraded }) : undefined}
      note={!cloudflare ? 'Connect a Cloudflare credential in settings.' : cfError ?? (cfData?.partial ? 'Partial list · healthy / observed tunnels' : 'Healthy / observed tunnels')}
      loading={Boolean(cloudflare) && tunnels === undefined} failed={!!cfError} navigate={open(cloudflare ? 'network' : 'settings')}/>
    <Metric title="Pangolin sites" icon={Cloud} value={siteData ? count(siteData.online) + ' / ' + count(siteData.total) : '—'}
      details={siteData?.unknown ? t('{count} without reported status', { count: siteData.unknown }) : undefined}
      note={!pangolin ? 'Connect a Pangolin credential in settings.' : siteError ?? (siteData?.partial ? 'Partial list · online / observed sites' : 'Online / observed sites')}
      loading={pangolin && sites === undefined} failed={!!siteError} navigate={open(pangolin ? 'network' : 'settings')}/>
    <GatewayMetrics id={id} enabled={!!cloudflare} navigate={open(cloudflare ? 'ai' : 'settings')}/>
    <Metric title="R2 storage" icon={Box} value={storageValue}
      details={r2Data ? r2Data.time + ' · ' + (r2?.bucket ?? '') : undefined}
      note={!r2Enabled ? (r2?.bucket && cloudflare ? 'The configured R2 bucket uses a different Cloudflare account.' : 'Set a default R2 bucket and Cloudflare analytics access.')
        : r2Error ?? (storage === null ? 'No R2 snapshot was returned for the past seven days.' : 'Latest payload bytes · Cloudflare R2 analytics')}
      loading={r2Enabled && storage === undefined} failed={!!r2Error} navigate={open(r2Enabled ? 'tools' : 'settings')}/>
    <Metric title="Workers AI allowance" icon={Sparkles} value={neurons === undefined ? '—' : number.format(Math.max(0, freeDailyNeurons - neurons))}
      note={neurons === undefined ? '10,000 free Neurons per day · resets at 00:00 UTC' : 'Manually recorded from the Cloudflare dashboard'}
      navigate={open(cloudflare ? 'ai' : 'settings')}/>
  </div>
}

function TailnetMetric({ id, provider, enabled, navigate }: { id: string; provider: TailnetProvider; enabled: boolean; navigate: () => void }) {
  const { t, language } = useLanguage()
  const load = useCallback(async () => onlineCounts((await tailnetApi.devices(id, provider)).map(device => device.online)), [id, provider])
  const result = useProviderQuery(enabled ? load : undefined).data
  const number = new Intl.NumberFormat(language)
  const data = typeof result === 'object' ? result : undefined
  const error = typeof result === 'string' ? result : undefined
  return <Metric title={provider === 'tailscale' ? 'Tailscale devices' : 'Headscale devices'} icon={Activity}
    value={data ? (data.online === null ? '—' : number.format(data.online)) + ' / ' + number.format(data.total) : '—'}
    details={data?.unknown ? t('{count} without reported status', { count: data.unknown }) : undefined}
    note={!enabled ? 'Connect a Tailscale or Headscale credential.' : error ?? 'Online / observed devices'}
    loading={enabled && result === undefined} failed={!!error} navigate={navigate}/>
}

function GatewayMetrics({ id, enabled, navigate }: { id: string; enabled: boolean; navigate: () => void }) {
  const { language, t } = useLanguage()
  const load = useCallback(async () => {
    const first = (await gatewayApi.list(id, 1)).items[0]
    if (!first) return null
    return { id: first.id, data: summarizeGatewayLogs((await gatewayApi.logs(id, first.id, 1)).items) }
  }, [id])
  const result = useProviderQuery(enabled ? load : undefined).data
  const data = typeof result === 'object' ? result : undefined
  const note = !enabled ? 'Connect a Cloudflare credential in settings.' : typeof result === 'string' ? result
    : result === null ? 'No gateways on this page.' : 'First gateway · newest Legacy Logs page today UTC'
  const tokens = data?.data.tokens
  const rate = data?.data.hitRate
  const percent = new Intl.NumberFormat(language, { style: 'percent', maximumFractionDigits: 1 })
  return <>
    <Metric title="Gateway cache hit" icon={Cloud} value={rate == null ? '—' : percent.format(rate)} note={note}
      details={data && t('{gateway} · {count} reporting rows', { gateway: data.id, count: data.data.cacheCoverage }) || undefined}
      loading={enabled && result === undefined} failed={typeof result === 'string'} navigate={navigate}/>
    <Metric title="Sample tokens" icon={Sparkles} value={tokens == null ? '—' : new Intl.NumberFormat(language).format(tokens)} note={note}
      details={data && t('{gateway} · {count} reporting rows', { gateway: data.id, count: data.data.tokenCoverage }) || undefined}
      loading={enabled && result === undefined} failed={typeof result === 'string'} navigate={navigate}/>
  </>
}

function formatBytes(bytes: number, number: Intl.NumberFormat) {
  const index = bytes ? Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), 4) : 0
  const unit = ['B', 'KiB', 'MiB', 'GiB', 'TiB'][index]
  return number.format(Math.round(bytes / 1024 ** index * 100) / 100) + ' ' + unit
}
