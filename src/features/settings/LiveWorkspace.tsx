import { useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { Lock, RefreshCw, ShieldCheck, Unplug } from 'lucide-react'
import { Button } from '../../components/ui/button'
import { useLanguage } from '../../components/Language'
import { errorText, live, providerLabels, providers, type Probe, type Profile, type Provider, type Proxy } from '../../model/live'
import type { IncomingFile } from '../../model/storage'
import type { Page } from '../../model/types'
import type { DomainTarget } from '../../model/dns'
import { LiveDomains } from '../domains/LiveDomains'
import { LiveOverview } from '../overview/LiveOverview'
import { R2Browser } from '../tools/R2Browser'
import { EmailRouting } from '../tools/EmailRouting'
import { Resend } from '../tools/Resend'
import { TailnetPanel } from '../network/TailnetPanel'
import { ZeroTrust } from '../network/ZeroTrust'
import { Pangolin } from '../network/Pangolin'
import { Deployments } from '../edge/Deployments'
import { Gateways } from '../edge/Gateways'
import { WorkersAi } from '../edge/WorkersAi'
import { clearNeuronSnapshot } from '../../model/workersAi'

const resourceLabel: Record<Provider, string> = {
  cloudflare: 'Cloudflare account ID', r2: 'Cloudflare account ID',
  tailscale: 'Tailnet (use - for your default tailnet)', headscale: 'Instance label (optional)',
  pangolin: 'Organization ID', resend: 'Sending domain (optional)', resend_observe: '',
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
      <div className="panel-head"><h2>{t('Provider credentials')}</h2><span className="eyebrow">{t('Local vault')}</span></div>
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
        {provider !== 'resend_observe' && <label key={provider}>{t(resourceLabel[provider])}<input name="resource" autoComplete="off"
          defaultValue={profile.credentials.find(item => item.provider === provider)?.resource ?? ''}
          required={provider !== 'resend' && provider !== 'headscale'} maxLength={255}/></label>}
        {provider === 'resend_observe' && <p className="muted">{t('Resend requires a full-access key for usage and logs. CFDeck only uses this credential for reads.')}</p>}
        {(provider === 'headscale' || provider === 'pangolin') &&
          <label key={provider + '-origin'}>{t(provider === 'pangolin' ? 'Integration API HTTPS origin' : 'HTTPS origin')}<input name="origin" required type="url" placeholder="https://host.example"
            defaultValue={profile.credentials.find(item => item.provider === provider)?.origin ?? ''}/></label>}
        {provider === 'r2' && <>
          <label>{t('Access key ID')}<input name="key-id" required autoComplete="off" maxLength={128}/></label>
          <label>{t('Default bucket (optional)')}<input name="bucket" maxLength={63} autoComplete="off" defaultValue={profile.credentials.find(item => item.provider === 'r2')?.bucket ?? ''}/></label>
          <label>{t('Public HTTPS origin (optional)')}<input name="origin" type="url" placeholder="https://assets.example" autoComplete="off" defaultValue={profile.credentials.find(item => item.provider === 'r2')?.origin ?? ''}/></label>
        </>}
        <label>{t(provider === 'r2' ? 'Secret access key' : 'API credential')}<input name="secret" type="password" required maxLength={4096} autoComplete="off"/></label>
        {provider !== 'resend_observe' && provider !== 'pangolin' && <label className="inline-label"><input name="writes" type="checkbox"/>{t('Allow explicitly confirmed writes')}</label>}
        <Button type="submit" variant="default" disabled={busy}>{t('Save credential')}</Button>
      </form>
      {profile.credentials.map(item => <div className="record" key={item.provider}>
        <ShieldCheck size={16}/>
        <span className="record-name"><strong>{t(providerLabels[item.provider])}</strong><small>{item.resource || item.origin || t('Configured')} · {t(item.allowWrites ? 'Writes enabled' : 'Read only in CFDeck')}</small></span>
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

export function LiveWorkspace({ page, onSettings, onDemo, onNavigate, incomingFile, onIncomingConsumed, domainTarget, clearDomainTarget, aliasTarget }: {
  page: Page; onSettings: () => void; onDemo: () => void; onNavigate: (page: Page) => void
  incomingFile?: IncomingFile; onIncomingConsumed: () => void; domainTarget?: DomainTarget
  clearDomainTarget: () => void; aliasTarget: number
}) {
  const { t } = useLanguage()
  const [state, setState] = useState<'loading' | 'locked' | 'unlocked'>('loading')
  const [exists, setExists] = useState(false)
  const [legacy, setLegacy] = useState(false)
  const [profiles, setProfiles] = useState<Profile[]>([])
  const [selected, setSelected] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const native = isTauri()
  const targeted = page === 'domains' && domainTarget ? profiles.find(item => item.id === domainTarget.profileId) : undefined
  const profile = targeted ?? profiles.find(item => item.id === selected) ?? profiles[0]
  const targetId = targeted?.id
  useEffect(() => {if (targetId) setSelected(targetId)}, [targetId])

  useEffect(() => {
    if (!native) return
    let cancelled = false
    void live.status().then(async status => {
      if (cancelled) return
      setExists(status.exists)
      setLegacy(status.legacy)
      if (!status.unlocked) { setState('locked'); return }
      const available = await live.profiles()
      if (cancelled) return
      setProfiles(available)
      setState('unlocked')
    }).catch(problem => { if (!cancelled) { setError(errorText(problem)); setState('locked') } })
    return () => { cancelled = true }
  }, [native])

  useEffect(() => {
    if (state !== 'unlocked') return
    let cancelled = false
    const clock = window.setInterval(() => {
      void live.status().then(status => {
        if (!cancelled && !status.unlocked) { clearDomainTarget(); setProfiles([]); setState('locked') }
      }).catch(() => {
        if (!cancelled) { clearDomainTarget(); setProfiles([]); setState('locked') }
      })
    }, 5000)
    return () => { cancelled = true; window.clearInterval(clock) }
  }, [state,clearDomainTarget])

  async function run(action: () => Promise<void>) {
    setError(''); setBusy(true)
    try { await action() }
    catch (problem) { setError(errorText(problem)) }
    finally { setBusy(false) }
  }

  const leave = <Button disabled={busy} onClick={() => void run(async () => {
    if (native && state === 'unlocked') await live.lock()
    onDemo()
  })}>{t('Return to Demo')}</Button>

  return <div className="stack">
    <section className="panel">
      <div className="panel-head"><h2>{t(native ? 'Credential vault' : 'Live requires the native app')}</h2>
        <span className="eyebrow">{t(native ? state : 'Browser preview')}</span></div>
      {!native ? leave : state === 'loading' ? <p className="muted" aria-busy="true">{t('Checking vault…')}</p>
        : state === 'locked' ? <form className="settings-form" onSubmit={event => {
          event.preventDefault()
          const form = event.currentTarget
          const password = String(new FormData(form).get('passphrase') ?? '')
          form.reset()
          void run(async () => {
            setProfiles(await live.unlock(password)); setExists(true); setState('unlocked')
          })
        }}>
          <p className="muted">{t(exists ? 'Unlock your encrypted credentials.' : 'Create a passphrase of at least 12 characters. It cannot be recovered.')}</p>
          {legacy && !exists && <p className="notice">{t('A preview vault was found. CFDeck will keep it intact. Create a separate vault and enter your credentials again.')}</p>}
          <label>{t('Vault passphrase')}<input name="passphrase" type="password" required autoComplete={exists ? 'current-password' : 'new-password'} maxLength={512}/></label>
          <div className="actions"><Button type="submit" variant="default" disabled={busy}>{t(exists ? 'Unlock vault' : 'Create vault')}</Button>{leave}</div>
        </form> : <>
          <div className="actions">
            {profiles.length > 0 && <label className="inline-label">{t('Profile')}<select value={profile?.id ?? ''} onChange={event => {clearDomainTarget();setSelected(event.target.value)}}>
              {profiles.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label>}
            <Button disabled={busy} onClick={() => void run(async () => { await live.lock(); clearDomainTarget(); setProfiles([]); setState('locked') })}><Lock size={15}/>{t('Lock')}</Button>
            {leave}
          </div>
          {page === 'settings' && <form className="actions profile-add" onSubmit={event => {
            event.preventDefault()
            const form = event.currentTarget
            const name = String(new FormData(form).get('name') ?? '')
            void run(async () => {
              const result = await live.create(name)
              setProfiles(items => [...items, result]); setSelected(result.id); form.reset()
            })
          }}><label className="inline-label">{t('New profile')}<input required name="name" maxLength={80}/></label><Button disabled={busy} type="submit" variant="default">{t('Create profile')}</Button></form>}
        </>}
      {error && <div className="notice" role="alert">{t(error)}</div>}
    </section>
    {state === 'unlocked' && page === 'settings' && profile && <ProfileSettings key={profile.id} profile={profile}
      onChange={next => setProfiles(items => items.map(item => item.id === next.id ? next : item))}
      onRemove={async () => { await live.remove(profile.id); clearNeuronSnapshot(profile.id); setProfiles(items => items.filter(item => item.id !== profile.id)); setSelected('') }}/>}
    {state === 'unlocked' && page === 'overview' && profile && <LiveOverview key={profile.id} profile={profile} onNavigate={onNavigate}/>}
    {state === 'unlocked' && page === 'domains' && profile && <LiveDomains key={profile.id + ':' + (targeted ? domainTarget?.sequence : '')} profile={profile} onSettings={onSettings} target={targeted ? domainTarget : undefined}/>}
    {state === 'unlocked' && page === 'ai' && profile && <div className="stack" key={profile.id}>
      <Deployments profile={profile} onSettings={onSettings}/>
      <Gateways profile={profile} onSettings={onSettings}/>
      <WorkersAi profile={profile} onSettings={onSettings}/>
    </div>}
    {state === 'unlocked' && page === 'network' && profile && <div className="stack" key={profile.id}>
      <TailnetPanel profile={profile} onSettings={onSettings}/>
      <ZeroTrust profile={profile} onSettings={onSettings}/>
      <Pangolin profile={profile} onSettings={onSettings}/>
    </div>}
    {state === 'unlocked' && page === 'tools' && profile && <div className="stack" key={profile.id}>
      <R2Browser profile={profile} onSettings={onSettings} incomingFile={incomingFile} onIncomingConsumed={onIncomingConsumed}/>
      <EmailRouting aliasTarget={aliasTarget} profile={profile} onSettings={onSettings}/>
      <Resend profile={profile} onSettings={onSettings}/>
    </div>}
    {state === 'unlocked' && page !== 'settings' && !profile && <section className="panel">
      <div className="panel-head"><h2>{t('Create a profile')}</h2></div>
      <p className="muted">{t('Add provider credentials to an encrypted local profile.')}</p>
      <Button onClick={onSettings}>{t('Profile settings')}</Button>
    </section>}
  </div>
}
