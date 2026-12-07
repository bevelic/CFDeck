import { lazy, Suspense, useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { RefreshCw, ShieldCheck, Unplug } from 'lucide-react'
import { Button } from '../../components/ui/button'
import { useLanguage } from '../../components/Language'
import { errorText, live, providerLabels, providers, type Probe, type Profile, type Provider, type Proxy } from '../../model/live'
import type { IncomingFile } from '../../model/storage'
import type { Page } from '../../model/types'
import type { DomainTarget, TunnelTarget } from '../../model/dns'
import { LiveOverview } from '../overview/LiveOverview'
import { R2Browser } from '../tools/R2Browser'
import { EmailRouting } from '../tools/EmailRouting'
import { TailnetPanel } from '../network/TailnetPanel'
import { WorkersAi } from '../edge/WorkersAi'
import { clearNeuronSnapshot } from '../../model/workersAi'
import { ConnectCloudflare } from './ConnectCloudflare'

const Gateways = lazy(() => import('../edge/Gateways').then(module => ({default:module.Gateways})))
const Deployments = lazy(() => import('../edge/Deployments').then(module => ({default:module.Deployments})))
const Resend = lazy(() => import('../tools/Resend').then(module => ({default:module.Resend})))
const Pangolin = lazy(() => import('../network/Pangolin').then(module => ({default:module.Pangolin})))
const ZeroTrust = lazy(() => import('../network/ZeroTrust').then(module => ({default:module.ZeroTrust})))
const LiveDomains = lazy(() => import('../domains/LiveDomains').then(module => ({default:module.LiveDomains})))

const resourceLabel: Record<Provider, string> = {
  cloudflare: 'Cloudflare account ID', r2: 'Cloudflare account ID',
  tailscale: 'Tailnet (use - for your default tailnet)', headscale: 'Instance label (optional)',
  pangolin: 'Organization ID', resend: 'Sending domain (optional)', resend_observe: '', resend_schedule: '',
}

function ProfileSettings({ profile, onChange, onRemove }: {
  profile: Profile
  onChange: (profile: Profile) => void
  onRemove: () => Promise<void>
}) {
  const { t } = useLanguage()
  const [provider, setProvider] = useState<Provider>('cloudflare')
  const [proxy, setProxy] = useState<Proxy['mode']>(profile.proxyMode)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [probes, setProbes] = useState<Probe[]>([])
  const [confirmRemove, setConfirmRemove] = useState(false)

  async function run(action: () => Promise<void>) {
    setBusy(true); setError('')
    try { await action() }
    catch (problem) { setError(errorText(problem)) }
    finally { setBusy(false) }
  }

  return <div className="stack">
    <section className="panel">
      <div className="panel-head"><h2>{t('Connected services')}</h2></div>
      <p className="muted">{t('Start with the smallest read permission. Save a separate profile for another account.')}</p>
      <form className="settings-form" onSubmit={event => {
        event.preventDefault()
        const form = event.currentTarget
        const values = new FormData(form)
        const selected = provider
        const credential = {
          secret: String(values.get('secret') ?? ''),
          resource: String(values.get('resource') ?? '').trim(),
          origin: String(values.get('origin') ?? '').trim() || undefined,
          keyId: String(values.get('key-id') ?? '').trim() || undefined,
          bucket: String(values.get('bucket') ?? '').trim() || undefined,
          allowWrites: values.has('writes'),
        }
        const input = form.elements.namedItem('secret')
        if (input instanceof HTMLInputElement) input.value = ''
        void run(async () => { const updated = await live.credential(profile.id, selected, credential)
          if (selected === 'cloudflare' && profile.credentials.find(item => item.provider === 'cloudflare')?.resource !== credential.resource) clearNeuronSnapshot(profile.id)
          onChange(updated); setProbes([]) })
      }}>
        <label>{t('Provider')}<select value={provider} onChange={event => setProvider(event.target.value as Provider)}>
          {providers.map(item => <option key={item} value={item}>{t(providerLabels[item])}</option>)}</select></label>
        {provider !== 'resend_observe' && provider !== 'resend_schedule' && <label key={provider}>{t(resourceLabel[provider])}<input name="resource" autoComplete="off"
          defaultValue={profile.credentials.find(item => item.provider === provider)?.resource ?? ''}
          required={provider !== 'resend' && provider !== 'headscale'} maxLength={255}/></label>}
        {provider === 'resend_observe' && <p className="muted">{t('Resend requires a full-access key for usage and logs. CFDeck only uses this credential for reads.')}</p>}
        {provider === 'resend_schedule' && <p className="muted">{t('Resend schedule changes require a full-access key. This credential can also provide usage and logs.')}</p>}
        {(provider === 'headscale' || provider === 'pangolin') &&
          <label key={provider + '-origin'}>{t(provider === 'pangolin' ? 'Integration API HTTPS origin' : 'HTTPS origin')}<input name="origin" required type="url" placeholder="https://host.example"
            defaultValue={profile.credentials.find(item => item.provider === provider)?.origin ?? ''}/></label>}
        {provider === 'r2' && <>
          <label>{t('Access key ID')}<input name="key-id" required autoComplete="off" maxLength={128}/></label>
          <label>{t('Default bucket (optional)')}<input name="bucket" maxLength={63} autoComplete="off" defaultValue={profile.credentials.find(item => item.provider === 'r2')?.bucket ?? ''}/></label>
          <label>{t('Public HTTPS origin (optional)')}<input name="origin" type="url" placeholder="https://assets.example" autoComplete="off" defaultValue={profile.credentials.find(item => item.provider === 'r2')?.origin ?? ''}/></label>
        </>}
        <label>{t(provider === 'cloudflare' ? 'Cloudflare API token' : provider === 'r2' ? 'Secret access key' : 'API credential')}<input name="secret" type="password" required maxLength={4096} autoComplete="off"/></label>
        {provider !== 'resend_observe' && <label className="inline-label"><input name="writes" type="checkbox"/>{t('Allow explicitly confirmed writes')}</label>}
        <Button type="submit" variant="default" disabled={busy}>{t('Save credential')}</Button>
      </form>
      {profile.credentials.map(item => <div className="record" key={item.provider}>
        <ShieldCheck size={16}/>
        <span className="record-name"><strong>{t(providerLabels[item.provider])}</strong><small>{item.resource || item.origin || t('Configured')} · {t(item.allowWrites ? 'Writes enabled' : 'Read only in CFDeck')}</small></span>
        {item.provider === 'cloudflare' && <label className="inline-label"><input type="checkbox" checked={item.allowWrites} disabled={busy}
          onChange={event => { const enabled = event.target.checked; void run(async () => onChange(await live.setCloudflareWrites(profile.id, enabled))) }}/>{t('Allow changes after confirmation')}</label>}
        <Button disabled={busy} onClick={() => void run(async () => {
          const updated = await live.credential(profile.id, item.provider, null)
          if (item.provider === 'cloudflare') clearNeuronSnapshot(profile.id)
          onChange(updated); setProbes([])
        })}><Unplug size={14}/>{t('Disconnect')}</Button>
      </div>)}
    </section>
    <section className="panel">
      <div className="panel-head"><h2>{t('Network proxy')}</h2><span className="eyebrow">{t('Per profile')}</span></div>
      <form className="settings-form" onSubmit={event => {
        event.preventDefault()
        const form = event.currentTarget
        const values = new FormData(form)
        const config: Proxy = proxy === 'custom' ? {
          mode: 'custom', url: String(values.get('url') ?? '').trim(),
          username: String(values.get('username') ?? '') || undefined,
          password: String(values.get('password') ?? '') || undefined,
        } : { mode: proxy }
        const input = form.elements.namedItem('password')
        if (input instanceof HTMLInputElement) input.value = ''
        void run(async () => { onChange(await live.proxy(profile.id, config)); setProbes([]) })
      }}>
        <label>{t('Connection')}<select value={proxy} onChange={event => setProxy(event.target.value as Proxy['mode'])}><option value="system">{t('System settings')}</option><option value="direct">{t('Direct connection')}</option><option value="custom">{t('HTTP / SOCKS5 proxy')}</option></select></label>
        {proxy === 'custom' && <>
          <label>{t('Proxy URL')}<input name="url" required placeholder="socks5h://localhost:1080" maxLength={1024}/></label>
          <label>{t('Username (optional)')}<input name="username" maxLength={255} autoComplete="off"/></label>
          <label>{t('Password (optional)')}<input name="password" type="password" maxLength={1024} autoComplete="off"/></label>
        </>}
        <Button type="submit" disabled={busy}>{t('Save proxy')}</Button>
      </form>
    </section>
    <section className="panel">
      <div className="panel-head"><h2>{t('Verify connections')}</h2><Button disabled={busy || !profile.credentials.length} onClick={() => void run(async () => setProbes(await live.probe(profile.id)))}><RefreshCw size={14}/>{t('Run checks')}</Button></div>
      <p className="muted">{t('Checks read one resource per connector and never change provider state. A sending-only mail key can reject this read check.')}</p>
      {probes.map(item => <div className="record" key={item.provider}><span className="record-name"><strong>{t(providerLabels[item.provider])}</strong><small>{t(item.available ? 'Read check passed' : item.detail?.message ?? 'Unavailable')}</small></span></div>)}
    </section>
    <section className="panel">
      <div className="panel-head"><h2>{t('Remove profile')}</h2></div>
      <p className="muted">{t('Remove local credentials for this profile. It does not revoke tokens at their issuer.')}</p>
      {confirmRemove ? <div className="actions"><Button variant="danger" disabled={busy} onClick={() => void run(onRemove)}>{t('Confirm removal')}</Button><Button onClick={() => setConfirmRemove(false)}>{t('Keep profile')}</Button></div>
        : <Button variant="danger" onClick={() => setConfirmRemove(true)}>{t('Remove profile')}</Button>}
    </section>
    {error && <div className="notice" role="alert">{t(error)}</div>}
  </div>
}

export function LiveWorkspace({ page, onSettings, onDemo, onNavigate, incomingFile, onIncomingConsumed, domainTarget, tunnelTarget, clearDomainTarget, aliasTarget }: {
  page: Page; onSettings: () => void; onDemo: () => void; onNavigate: (page: Page) => void
  incomingFile?: IncomingFile; onIncomingConsumed: () => void; domainTarget?: DomainTarget; tunnelTarget?:TunnelTarget
  clearDomainTarget: () => void; aliasTarget: number
}) {
  const { t } = useLanguage()
  const [state, setState] = useState<'loading' | 'new' | 'ready' | 'failed'>('loading')
  const [legacy, setLegacy] = useState(false)
  const [advanced, setAdvanced] = useState(false)
  const [importing, setImporting] = useState(false)
  const [loadAttempt, setLoadAttempt] = useState(0)
  const [profiles, setProfiles] = useState<Profile[]>([])
  const [selected, setSelected] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const native = isTauri()
  const targetProfile=page==='domains'?domainTarget?.profileId:page==='network'?tunnelTarget?.profileId:undefined
  const targeted=targetProfile?profiles.find(item=>item.id===targetProfile):undefined
  const profile = targeted ?? profiles.find(item => item.id === selected) ?? profiles[0]
  const targetId = targeted?.id
  useEffect(() => {if (targetId) setSelected(targetId)}, [targetId])

  useEffect(() => {
    if (!native) return
    let cancelled = false
    void live.status().then(async status => {
      if (cancelled) return
      setLegacy(status.legacy)
      if (!status.unlocked) { setState('new'); return }
      const available = await live.profiles()
      if (cancelled) return
      setProfiles(available)
      setState('ready')
    }).catch(problem => { if (!cancelled) { setError(errorText(problem)); setState('failed') } })
    return () => { cancelled = true }
  }, [native, loadAttempt])

  async function run(action: () => Promise<void>) {
    setError(''); setBusy(true)
    try { await action() }
    catch (problem) { setError(errorText(problem)) }
    finally { setBusy(false) }
  }

  const newWorkspace = state === 'new'
  const needsConnection = newWorkspace || (state === 'ready' && !profiles.some(item => item.credentials.length))
  if (!native) return <section className="panel connect-panel">
    <div className="panel-head"><h1>{t('Connect Cloudflare')}</h1></div>
    <p className="muted">{t('Use the installed CFDeck app to connect your Cloudflare account.')}</p>
    {page === 'settings' ? <Button variant="ghost" onClick={onDemo}>{t('View sample data')}</Button> : <Button variant="ghost" onClick={onSettings}>{t('Settings')}</Button>}
  </section>

  if (state === 'loading' || state === 'failed') return <section className="panel connect-panel">
    {state === 'loading' ? <p className="muted" aria-busy="true">{t('Opening CFDeck…')}</p> : <>
      <p className="notice" role="alert">{t(error)}</p>
      <Button onClick={() => { setError(''); setState('loading'); setLoadAttempt(count => count + 1) }}>{t('Retry')}</Button>
    </>}
  </section>

  if (newWorkspace && legacy && importing) return <section className="panel connect-panel">
    <div className="panel-head"><h1>{t('Import previous accounts')}</h1></div>
    <p className="muted">{t('Enter your old passphrase once to keep your saved accounts. You will not need it again.')}</p>
    <form className="settings-form connect-form" onSubmit={event => {
      event.preventDefault()
      const form = event.currentTarget
      const password = String(new FormData(form).get('passphrase') ?? '')
      form.reset()
      void run(async () => {
        const previous = await live.migrate(password)
        setProfiles(previous); setLegacy(false); setState('ready'); setImporting(false)
        const cloudflare = previous.find(item => item.credentials.some(credential => credential.provider === 'cloudflare'))
        setSelected(cloudflare?.id ?? previous[0]?.id ?? '')
        onNavigate(cloudflare ? 'domains' : 'overview')
      })
    }}>
      <label className="connect-wide">{t('Previous passphrase')}<input name="passphrase" type="password" required disabled={busy} autoComplete="current-password" maxLength={512}/></label>
      <div className="actions"><Button type="submit" variant="default" disabled={busy}>{t('Import accounts')}</Button>
        <Button variant="ghost" disabled={busy} onClick={() => { setError(''); setImporting(false) }}>{t('Cancel')}</Button></div>
      {error && <p className="notice" role="alert">{t(error)}</p>}
    </form>
  </section>

  if (needsConnection && (!advanced || page !== 'settings')) return <ConnectCloudflare
    id={profile?.id} busy={busy} error={error} run={run}
    onOtherServices={() => void run(async () => {
      if (newWorkspace) {
        setProfiles(await live.initialize()); setState('ready')
      }
      setAdvanced(true); onSettings()
    })}
    onDemo={newWorkspace && page === 'settings' ? onDemo : undefined}
    onMigrate={newWorkspace && legacy ? () => { setError(''); setImporting(true) } : undefined}
    onConnected={(connected,tunnelOnly) => {
      setProfiles(items => items.some(item => item.id === connected.id) ? items.map(item => item.id === connected.id ? connected : item) : [...items, connected])
      setSelected(connected.id); setState('ready'); setAdvanced(false); onNavigate(tunnelOnly ? 'network' : 'domains')
    }}
  />

  return <div className="stack">
    {(page === 'settings' || profiles.length > 1) && <section className="panel">
      {page === 'settings' && <div className="panel-head"><h2>{t('Accounts')}</h2></div>}
      {profiles.length > 0 && <div className="actions">
        <label className="inline-label">{t('Profile')}<select value={profile?.id ?? ''} onChange={event => {clearDomainTarget();setSelected(event.target.value)}}>
              {profiles.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label>
      </div>}
          {page === 'settings' && <form className="actions profile-add" onSubmit={event => {
            event.preventDefault()
            const form = event.currentTarget
            const name = String(new FormData(form).get('name') ?? '')
            void run(async () => {
              const result = await live.create(name)
              setProfiles(items => [...items, result]); setSelected(result.id); form.reset()
            })
          }}><label className="inline-label">{t('New profile')}<input required name="name" maxLength={80}/></label><Button disabled={busy} type="submit" variant="default">{t('Create profile')}</Button></form>}
      {error && <div className="notice" role="alert">{t(error)}</div>}
    </section>}
    {state === 'ready' && page === 'settings' && profile && <ProfileSettings key={profile.id} profile={profile}
      onChange={next => setProfiles(items => items.map(item => item.id === next.id ? next : item))}
      onRemove={async () => { await live.remove(profile.id); clearNeuronSnapshot(profile.id); setProfiles(items => items.filter(item => item.id !== profile.id)); setSelected('') }}/>}
    {state === 'ready' && page === 'overview' && profile && <LiveOverview key={profile.id} profile={profile} onNavigate={onNavigate}/>}
    {state === 'ready' && page === 'domains' && profile && <Suspense fallback={<p aria-busy="true">{t('Loading zones…')}</p>}>
      <LiveDomains key={profile.id + ':' + (targeted ? domainTarget?.sequence : '')} profile={profile} onSettings={onSettings} target={targeted ? domainTarget : undefined}/>
    </Suspense>}
    {state === 'ready' && page === 'ai' && profile && <div className="stack" key={profile.id}>
      <Suspense fallback={<p aria-busy="true">{t('Loading deployment tools…')}</p>}><Deployments profile={profile} onSettings={onSettings}/></Suspense>
      <Suspense fallback={<p aria-busy="true">{t('Loading AI gateways…')}</p>}><Gateways profile={profile} onSettings={onSettings}/></Suspense>
      <WorkersAi profile={profile} onSettings={onSettings}/>
    </div>}
    {state === 'ready' && page === 'network' && profile && <div className="stack" key={profile.id}>
      <TailnetPanel profile={profile} onSettings={onSettings}/>
      <Suspense fallback={<p aria-busy="true">{t('Loading Cloudflare tunnels…')}</p>}><ZeroTrust profile={profile} onSettings={onSettings} target={targeted?tunnelTarget:undefined} clearTarget={clearDomainTarget}/></Suspense>
      <Suspense fallback={<p aria-busy="true">{t('Loading Pangolin resources…')}</p>}><Pangolin profile={profile} onSettings={onSettings}/></Suspense>
    </div>}
    {state === 'ready' && page === 'tools' && profile && <div className="stack" key={profile.id}>
      <R2Browser profile={profile} onSettings={onSettings} incomingFile={incomingFile} onIncomingConsumed={onIncomingConsumed}/>
      <EmailRouting aliasTarget={aliasTarget} profile={profile} onSettings={onSettings}/>
      <Suspense fallback={<p aria-busy="true">{t('Loading Resend…')}</p>}><Resend profile={profile} onSettings={onSettings}/></Suspense>
    </div>}
  </div>
}
