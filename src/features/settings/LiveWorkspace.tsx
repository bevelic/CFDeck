import { lazy, Suspense, useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { RefreshCw, ShieldCheck, Unplug } from 'lucide-react'
import { Button } from '../../components/ui/button'
import { useLanguage } from '../../components/Language'
import { errorText, live, providerLabels, hasCredentials, type Probe, type Profile, type Provider, type Proxy } from '../../model/live'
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
import { CloudflareSettings } from './CloudflareSettings'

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
  const [provider, setProvider] = useState<Provider>('tailscale')
  const [showOther, setShowOther] = useState(false)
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
    {error && <div className="notice" role="alert">{t(error)}</div>}
    <CloudflareSettings profile={profile} busy={busy} run={run} onChange={updated => {onChange(updated);setProbes([])}}/>
    <section className="panel stack credential-panel">
      <div className="panel-head"><h2>{t('Optional integrations')}</h2><Button aria-expanded={showOther} onClick={() => setShowOther(!showOther)}>{t(showOther ? 'Cancel' : 'Add integration')}</Button></div>
      <p className="muted">{t('Use separate credentials to connect Tailscale, Headscale, Pangolin or Resend.')}</p>
      {showOther && <form key={provider} className="settings-form" onSubmit={event => {
        event.preventDefault()
        const form = event.currentTarget
        const values = new FormData(form)
        const credential = {
          secret: String(values.get('secret') ?? '').trim(),
          resource: String(values.get('resource') ?? '').trim(),
          origin: String(values.get('origin') ?? '').trim() || undefined,
          allowWrites: values.has('writes'),
        }
        void run(async () => {
          onChange(await live.credential(profile.id, provider, credential))
          setProbes([]); form.reset(); setShowOther(false)
        })
      }}>
        <label>{t('Integration')}<select value={provider.startsWith('resend') ? 'resend' : provider} disabled={busy} onChange={event => setProvider(event.target.value as Provider)}>
          <option value="tailscale">Tailscale</option><option value="headscale">Headscale</option><option value="pangolin">Pangolin</option><option value="resend">Resend</option>
        </select></label>
        {provider.startsWith('resend') && <label>{t('Resend key purpose')}<select disabled={busy} value={provider} onChange={event => setProvider(event.target.value as Provider)}>
          <option value="resend">{t('Sending')}</option><option value="resend_observe">{t('Usage and logs')}</option>
          <option value="resend_schedule">{t('Schedule management')}</option>
        </select></label>}
        {provider !== 'resend_observe' && provider !== 'resend_schedule' && <label>{t(resourceLabel[provider])}<input name="resource" autoComplete="off"
          defaultValue={profile.credentials.find(item => item.provider === provider)?.resource ?? ''}
          required={provider !== 'resend' && provider !== 'headscale'} maxLength={255} disabled={busy}/></label>}
        {provider === 'resend_observe' && <p className="muted">{t('Resend requires a full-access key for usage and logs. CFDeck only uses this credential for reads.')}</p>}
        {provider === 'resend_schedule' && <p className="muted">{t('Resend schedule changes require a full-access key. This credential can also provide usage and logs.')}</p>}
        {(provider === 'headscale' || provider === 'pangolin') &&
          <label>{t(provider === 'pangolin' ? 'Integration API HTTPS origin' : 'HTTPS origin')}<input name="origin" required type="url" placeholder="https://host.example"
            disabled={busy} defaultValue={profile.credentials.find(item => item.provider === provider)?.origin ?? ''}/></label>}
        <label>{t('API credential')}<input name="secret" type="password" required maxLength={4096} autoComplete="off" disabled={busy}/></label>
        {provider !== 'resend_observe' && <label className="inline-label"><input name="writes" type="checkbox" disabled={busy}
          defaultChecked={profile.credentials.find(item => item.provider === provider)?.allowWrites}/>{t('Allow explicitly confirmed writes')}</label>}
        <Button type="submit" variant="default" disabled={busy}>{t('Save credential')}</Button>
      </form>}
      {profile.credentials.filter(item => item.provider !== 'cloudflare' && item.provider !== 'r2').map(item => <div className="record credential-row" key={item.provider}>
        <ShieldCheck size={16}/>
        <span className="record-name"><strong>{t(providerLabels[item.provider])}</strong><small>{item.resource || item.origin || t('Configured')} · {t(item.allowWrites ? 'Writes enabled' : 'Read only in CFDeck')}</small></span>
        <Button disabled={busy} onClick={() => void run(async () => {onChange(await live.credential(profile.id, item.provider, null));setProbes([])})}><Unplug size={14}/>{t('Disconnect')}</Button>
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
      <div className="panel-head"><h2>{t('Verify connections')}</h2><Button disabled={busy || !hasCredentials(profile)} onClick={() => void run(async () => setProbes(await live.probe(profile.id)))}><RefreshCw size={14}/>{t('Run checks')}</Button></div>
      <p className="muted">{t('Checks are read-only. A Cloudflare token check confirms token status, not product permissions. Check permissions in the corresponding feature.')}</p>
      {probes.map(item => <div className="record" key={item.tokenId ?? item.provider}><span className="record-name"><strong>{
        item.provider === 'cloudflare' ? profile.cloudflareTokens?.find(token => token.id === item.tokenId)?.label ?? profile.cloudflareDefault?.label ?? t('Default API token')
          : t(providerLabels[item.provider])
      }</strong><small>{t(item.available ? (item.provider === 'cloudflare' ? 'Token is active' : 'Read check passed') : item.detail?.message ?? 'Unavailable')}</small></span></div>)}
    </section>
    <section className="panel">
      <div className="panel-head"><h2>{t('Remove profile')}</h2></div>
      <p className="muted">{t('Remove local credentials for this profile. It does not revoke tokens at their issuer.')}</p>
      {confirmRemove ? <div className="actions"><Button variant="danger" disabled={busy} onClick={() => void run(onRemove)}>{t('Confirm removal')}</Button><Button onClick={() => setConfirmRemove(false)}>{t('Keep profile')}</Button></div>
        : <Button variant="danger" onClick={() => setConfirmRemove(true)}>{t('Remove profile')}</Button>}
    </section>
  </div>
}

export function LiveWorkspace({ page, onSettings, onDemo, onNavigate, incomingFile, onIncomingConsumed, domainTarget, tunnelTarget, clearDomainTarget, aliasTarget }: {
  page: Page; onSettings: () => void; onDemo: () => void; onNavigate: (page: Page) => void
  incomingFile?: IncomingFile; onIncomingConsumed: () => void; domainTarget?: DomainTarget; tunnelTarget?:TunnelTarget
  clearDomainTarget: () => void; aliasTarget: number
}) {
  const { t } = useLanguage()
  const [state, setState] = useState<'loading' | 'new' | 'ready' | 'failed' | 'keychain-migration'>('loading')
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
      if (status.needsKeychainMigration) { setState('keychain-migration'); return }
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
  const needsConnection = newWorkspace || (state === 'ready' && !profiles.some(hasCredentials))
  if (!native) return <section className="panel connect-panel">
    <div className="panel-head"><h1>{t('Connect Cloudflare')}</h1></div>
    <p className="muted">{t('Use the installed CFDeck app to connect your Cloudflare account.')}</p>
    {page === 'settings' ? <Button variant="ghost" onClick={onDemo}>{t('View sample data')}</Button> : <Button variant="ghost" onClick={onSettings}>{t('Settings')}</Button>}
  </section>

  if (state === 'keychain-migration') return <section className="panel connect-panel">
    <div className="panel-head"><h1>{t('Keep your saved accounts')}</h1></div>
    <p className="muted">{t('Move the encryption key from macOS Keychain to CFDeck’s local app data. macOS may ask for your login Keychain password once. You will not need to enter your tokens again.')}</p>
    <div className="actions"><Button variant="default" disabled={busy} onClick={() => void run(async () => {
      const accounts = await live.migrateKeychain()
      setProfiles(accounts)
      setSelected(accounts.find(hasCredentials)?.id ?? accounts[0]?.id ?? '')
      setState('ready')
      onNavigate('overview')
    })}>{t(busy ? 'Moving accounts…' : 'Move to local storage')}</Button></div>
    {error && <p className="notice" role="alert">{t(error)}</p>}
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
        onNavigate('overview')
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
    onConnected={connected => {
      setProfiles(items => items.some(item => item.id === connected.id) ? items.map(item => item.id === connected.id ? connected : item) : [...items, connected])
      setSelected(connected.id); setState('ready'); setAdvanced(false); onNavigate('overview')
    }}
  />

  return <div className="stack">
    {(page === 'settings' || profiles.length > 1) && <section className="panel">
      {page === 'settings' && <><div className="panel-head"><h2>{t('Accounts')}</h2></div>
        <p className="muted">{t('Each profile groups one Cloudflare account and any optional integrations.')}</p></>}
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
      onChange={next => {
        const oldAccount = profile.credentials.find(item => item.provider === 'cloudflare')?.resource
          ?? profile.cloudflareTokens?.[0]?.resource
        const newAccount = next.credentials.find(item => item.provider === 'cloudflare')?.resource
          ?? next.cloudflareTokens?.[0]?.resource
        if (oldAccount?.toLowerCase() !== newAccount?.toLowerCase()) clearNeuronSnapshot(profile.id)
        setProfiles(items => items.map(item => item.id === next.id ? next : item))
      }}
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
