import { useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { Lock, RefreshCw, ShieldCheck, Unplug } from 'lucide-react'
import { Button } from '../../components/ui/button'
import { errorText, live, providerLabels, providers, type Probe, type Profile, type Provider, type Proxy } from '../../model/live'
import type { Page } from '../../model/types'

const resourceLabel: Record<Provider, string> = {
  cloudflare: 'Cloudflare account ID', r2: 'Cloudflare account ID',
  tailscale: 'Tailnet (use - for your default tailnet)', headscale: 'Instance label (optional)',
  pangolin: 'Organization ID', resend: 'Sending domain (optional)',
}

function ProfileSettings({ profile, onChange, onRemove }: {
  profile: Profile
  onChange: (profile: Profile) => void
  onRemove: () => Promise<void>
}) {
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
      <div className="panel-head"><h2>Provider credentials</h2><span className="eyebrow">Local vault</span></div>
      <p className="muted">Start with the smallest read permission. Save a separate profile for another account.</p>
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
          allowWrites: values.has('writes'),
        }
        const input = form.elements.namedItem('secret')
        if (input instanceof HTMLInputElement) input.value = ''
        void run(async () => { onChange(await live.credential(profile.id, selected, credential)); setProbes([]) })
      }}>
        <label>Provider<select value={provider} onChange={event => setProvider(event.target.value as Provider)}>
          {providers.map(item => <option key={item} value={item}>{providerLabels[item]}</option>)}</select></label>
        <label key={provider}>{resourceLabel[provider]}<input name="resource" autoComplete="off"
          defaultValue={profile.credentials.find(item => item.provider === provider)?.resource ?? ''}
          required={provider !== 'resend' && provider !== 'headscale'} maxLength={255}/></label>
        {(provider === 'headscale' || provider === 'pangolin') &&
          <label key={provider + '-origin'}>HTTPS origin<input name="origin" required type="url" placeholder="https://host.example"
            defaultValue={profile.credentials.find(item => item.provider === provider)?.origin ?? ''}/></label>}
        {provider === 'r2' && <label>Access key ID<input name="key-id" required autoComplete="off" maxLength={128}/></label>}
        <label>{provider === 'r2' ? 'Secret access key' : 'API credential'}<input name="secret" type="password" required maxLength={4096} autoComplete="off"/></label>
        <label className="inline-label"><input name="writes" type="checkbox"/>Allow explicitly confirmed writes</label>
        <Button type="submit" variant="default" disabled={busy}>Save credential</Button>
      </form>
      {profile.credentials.map(item => <div className="record" key={item.provider}>
        <ShieldCheck size={16}/>
        <span className="record-name"><strong>{providerLabels[item.provider]}</strong><small>{item.resource || item.origin || 'Configured'} · {item.allowWrites ? 'Writes enabled' : 'Read only in CFDeck'}</small></span>
        <Button disabled={busy} onClick={() => void run(async () => {
          onChange(await live.credential(profile.id, item.provider, null)); setProbes([])
        })}><Unplug size={14}/>Disconnect</Button>
      </div>)}
    </section>
    <section className="panel">
      <div className="panel-head"><h2>Network proxy</h2><span className="eyebrow">Per profile</span></div>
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
        <label>Connection<select value={proxy} onChange={event => setProxy(event.target.value as Proxy['mode'])}><option value="system">System settings</option><option value="direct">Direct connection</option><option value="custom">HTTP / SOCKS5 proxy</option></select></label>
        {proxy === 'custom' && <>
          <label>Proxy URL<input name="url" required placeholder="socks5h://localhost:1080" maxLength={1024}/></label>
          <label>Username (optional)<input name="username" maxLength={255} autoComplete="off"/></label>
          <label>Password (optional)<input name="password" type="password" maxLength={1024} autoComplete="off"/></label>
        </>}
        <Button type="submit" disabled={busy}>Save proxy</Button>
      </form>
    </section>
    <section className="panel">
      <div className="panel-head"><h2>Verify connections</h2><Button disabled={busy || !profile.credentials.length} onClick={() => void run(async () => setProbes(await live.probe(profile.id)))}><RefreshCw size={14}/>Run checks</Button></div>
      <p className="muted">Checks read one resource per connector and never change provider state. A sending-only mail key can reject this read check.</p>
      {probes.map(item => <div className="record" key={item.provider}><span className="record-name"><strong>{providerLabels[item.provider]}</strong><small>{item.available ? 'Read check passed' : item.detail?.message ?? 'Unavailable'}</small></span></div>)}
    </section>
    <section className="panel">
      <div className="panel-head"><h2>Remove profile</h2></div>
      <p className="muted">Remove local credentials for this profile. It does not revoke tokens at their issuer.</p>
      {confirmRemove ? <div className="actions"><Button variant="danger" disabled={busy} onClick={() => void run(onRemove)}>Confirm removal</Button><Button onClick={() => setConfirmRemove(false)}>Keep profile</Button></div>
        : <Button variant="danger" onClick={() => setConfirmRemove(true)}>Remove profile</Button>}
    </section>
    {error && <div className="notice" role="alert">{error}</div>}
  </div>
}

export function LiveWorkspace({ page, onSettings, onDemo }: { page: Page; onSettings: () => void; onDemo: () => void }) {
  const [state, setState] = useState<'loading' | 'locked' | 'unlocked'>('loading')
  const [exists, setExists] = useState(false)
  const [profiles, setProfiles] = useState<Profile[]>([])
  const [selected, setSelected] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const native = isTauri()
  const profile = profiles.find(item => item.id === selected) ?? profiles[0]

  useEffect(() => {
    if (!native) return
    let cancelled = false
    void live.status().then(async status => {
      if (cancelled) return
      setExists(status.exists)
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
        if (!cancelled && !status.unlocked) { setProfiles([]); setState('locked') }
      }).catch(() => {
        if (!cancelled) { setProfiles([]); setState('locked') }
      })
    }, 5000)
    return () => { cancelled = true; window.clearInterval(clock) }
  }, [state])

  async function run(action: () => Promise<void>) {
    setError(''); setBusy(true)
    try { await action() }
    catch (problem) { setError(errorText(problem)) }
    finally { setBusy(false) }
  }

  const leave = <Button disabled={busy} onClick={() => void run(async () => {
    if (native && state === 'unlocked') await live.lock()
    onDemo()
  })}>Return to Demo</Button>

  return <div className="stack">
    <section className="panel">
      <div className="panel-head"><h2>{native ? 'Credential vault' : 'Live requires the native app'}</h2>
        <span className="eyebrow">{native ? state : 'Browser preview'}</span></div>
      {!native ? leave : state === 'loading' ? <p className="muted" aria-busy="true">Checking vault…</p>
        : state === 'locked' ? <form className="settings-form" onSubmit={event => {
          event.preventDefault()
          const form = event.currentTarget
          const password = String(new FormData(form).get('passphrase') ?? '')
          form.reset()
          void run(async () => {
            setProfiles(await live.unlock(password)); setExists(true); setState('unlocked')
          })
        }}>
          <p className="muted">{exists ? 'Unlock your encrypted credentials.' : 'Create a passphrase of at least 12 characters. It cannot be recovered.'}</p>
          <label>Vault passphrase<input name="passphrase" type="password" required autoComplete={exists ? 'current-password' : 'new-password'} maxLength={512}/></label>
          <div className="actions"><Button type="submit" variant="default" disabled={busy}>{exists ? 'Unlock vault' : 'Create vault'}</Button>{leave}</div>
        </form> : <>
          <div className="actions">
            {profiles.length > 0 && <label className="inline-label">Profile<select value={profile?.id ?? ''} onChange={event => setSelected(event.target.value)}>
              {profiles.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label>}
            <Button disabled={busy} onClick={() => void run(async () => { await live.lock(); setProfiles([]); setState('locked') })}><Lock size={15}/>Lock</Button>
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
          }}><label className="inline-label">New profile<input required name="name" maxLength={80}/></label><Button disabled={busy} type="submit" variant="default">Create profile</Button></form>}
        </>}
      {error && <div className="notice" role="alert">{error}</div>}
    </section>
    {state === 'unlocked' && page === 'settings' && profile && <ProfileSettings key={profile.id} profile={profile}
      onChange={next => setProfiles(items => items.map(item => item.id === next.id ? next : item))}
      onRemove={async () => { await live.remove(profile.id); setProfiles(items => items.filter(item => item.id !== profile.id)); setSelected('') }}/>}
    {state === 'unlocked' && page !== 'settings' && <section className="panel">
      <div className="panel-head"><h2>{profile ? profile.name : 'Create a profile'}</h2></div>
      <p className="muted">{profile ? 'Manage and verify credentials in settings. This panel has no connected data feed yet.' : 'Add provider credentials to an encrypted local profile.'}</p>
      <Button onClick={onSettings}>Profile settings</Button>
    </section>}
  </div>
}
