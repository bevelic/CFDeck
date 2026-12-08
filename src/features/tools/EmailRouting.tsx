import { useEffect, useRef, useState } from 'react'
import { Mail, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { zones as sampleZones } from '../../demo/scenario'
import { dnsApi, type ListPage } from '../../model/dns'
import { canEditForwardingRule, changeDemoMail, demoMailData, emailApi, newAlias, type DemoMail, type EmailChange, type EmailRoutingData, type EmailRule } from '../../model/emailRouting'
import { cloudflareCredential, errorText, type Profile } from '../../model/live'
import type { Zone } from '../../model/types'

type Workspace = {profile: Profile; onSettings: () => void} | {demo: DemoMail; onDemoChange: (next: DemoMail) => void}

export function EmailRouting(workspace: Workspace & {aliasTarget?: number}) {
  const { t } = useLanguage()
  const panel = useRef<HTMLElement>(null)
  const aliasTarget = workspace.aliasTarget
  useEffect(() => {
    if (aliasTarget) {panel.current?.scrollIntoView({block:'start'}); panel.current?.focus({preventScroll:true})}
  }, [aliasTarget])
  const profile = 'profile' in workspace ? workspace.profile : undefined
  const cloudflare = cloudflareCredential(profile, 'email_routing')
  const [page, setPage] = useState(1)
  const [revision, setRevision] = useState(0)
  const [choice, setChoice] = useState('')
  const [result, setResult] = useState<{key: string; data: ListPage<Zone> | string}>()
  const id = profile?.id
  const key = JSON.stringify([id, page, revision])
  const connected = !!cloudflare
  useEffect(() => {
    if (!id || !connected) return
    let active = true
    void dnsApi.zones(id,page,'email_routing').then(
      data => { if (active) setResult({key,data}) },
      problem => { if (active) setResult({key,data:errorText(problem)}) },
    )
    return () => { active = false }
  }, [connected, id, key, page])

  const zones = !profile ? {items:sampleZones,totalPages:1} : result?.key === key ? result.data : undefined
  const zone = typeof zones !== 'string' ? zones?.items.find(item => item.id === choice) ?? zones?.items[0] : undefined
  return <section className="panel" tabIndex={-1} ref={panel}>
    <div className="panel-head"><h2>{t('Email Routing')}</h2>{!profile && <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    {'profile' in workspace && !cloudflare ? <>
      <p>{t('Connect a Cloudflare credential in settings.')}</p><Button onClick={workspace.onSettings}>{t('Profile settings')}</Button>
    </> : <>
      {typeof zones === 'string' ? <div className="notice" role="alert">{t(zones)} <Button onClick={() => setRevision(value => value+1)}>{t('Retry')}</Button></div>
        : !zones ? <p aria-busy="true">{t('Loading zones…')}</p>
        : <div className="actions">
          {zone ? <label className="inline-label">{t('Zone')}<select value={zone.id} onChange={event => setChoice(event.target.value)}>
            {zones.items.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label> : <p>{t('No zones returned.')}</p>}
          <PageButtons page={page} last={zones.totalPages} count={zones.items.length} change={setPage}/>
        </div>}
      {zone && <ZoneRoutes key={zone.id} {...workspace} zone={zone}/>}
    </>}
  </section>
}

function PageButtons({page,last,count,change,disabled}: {page: number; last: number | null; count: number; change: (page: number) => void; disabled?: boolean}) {
  const {t} = useLanguage()
  const hasNext = last != null ? page < last : count >= 50
  if (page === 1 && !hasNext) return null
  return <div className="actions list-pages"><Button disabled={disabled || page === 1} onClick={() => change(page-1)}>{t('Previous')}</Button>
    <span>{t('Page {page}',{page})}</span><Button disabled={disabled || !hasNext} onClick={() => change(page+1)}>{t('Next')}</Button></div>
}

function RuleSummary({rule}: {rule: EmailRule}) {
  const {t} = useLanguage()
  const target = rule.matchers.find(matcher => matcher.type === 'literal')?.value
  const enabled = rule.enabled === true ? 'Enabled' : rule.enabled === false ? 'Disabled' : 'Unknown'
  const labels: Record<string, string> = {drop:'Drop', forward:'Forward', worker:'Email Worker'}
  return <div className="record email-rule"><Mail size={16}/><span className="record-name">
    <strong>{target ?? rule.name ?? t('Catch-all')}</strong>
    <small>{rule.actions.map(action => [t(labels[action.type] ?? 'Unknown action'), ...(action.value ?? [])].join(' · ')).join(' / ') || t('Unknown action')}</small>
  </span><span className="tag">{t(enabled)}</span></div>
}

function ZoneRoutes(workspace: Workspace & {zone: Zone}) {
  const {t} = useLanguage()
  const {zone} = workspace
  const profile = 'profile' in workspace ? workspace.profile : undefined
  const id = profile?.id
  const canWrite = !profile || cloudflareCredential(profile, 'email_routing')?.allowWrites === true
  const [page, setPage] = useState(1)
  const [addressPage, setAddressPage] = useState(1)
  const [revision, setRevision] = useState(0)
  const [result, setResult] = useState<{key: string; data: EmailRoutingData | string}>()
  const [destinationId, setDestination] = useState('')
  const [named, setNamed] = useState(false)
  const [aliasName, setAliasName] = useState('')
  const [prefix, setPrefix] = useState('shop')
  const [pending, setPending] = useState<EmailChange>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [addressDraft, setAddressDraft] = useState('')
  const [addressReview, setAddressReview] = useState('')
  const [catchEdit, setCatchEdit] = useState<{enabled: boolean; forward: boolean}>()
  const key = JSON.stringify([id, zone.id, page,addressPage, revision])

  useEffect(() => {
    if (!id) return
    let active = true
    void emailApi.load(id,zone.id,page,addressPage).then(
      data => { if (active) setResult({key,data}) },
      problem => { if (active) setResult({key,data:errorText(problem)}) },
    )
    return () => { active = false }
  }, [addressPage, id,key,page,zone.id])

  const data = 'demo' in workspace ? demoMailData(workspace.demo,zone.id) : result?.key === key ? result.data : undefined
  async function change() {
    if (!pending || !canWrite || busy) return
    setBusy(true); setError(''); setNotice('')
    try {
      if ('demo' in workspace) workspace.onDemoChange(changeDemoMail(workspace.demo,zone.id,pending))
      else await emailApi.change(workspace.profile.id,zone.id,pending)
      setNotice(pending.operation === 'createAlias' ? pending.alias : pending.operation === 'catchAll' ? 'Catch-all updated.' : pending.operation === 'deleteRule' ? 'Email rule deleted.' : 'Email rule updated.')
    } catch (problem) {
      const unknown = typeof problem === 'object' && problem && 'kind' in problem && ['timeout','network','upstream','response','response_size','unknown_outcome'].includes(String(problem.kind))
      if (unknown) {
        setError('Cloudflare did not confirm the change. Check the rules before trying again.')
        if (pending.operation === 'createAlias') setNotice(pending.alias)
      } else setError(errorText(problem))
    } finally {
      setPending(undefined); setCatchEdit(undefined); setBusy(false); setPage(1); setRevision(value => value+1)
    }
  }

  async function copy(value: string) {
    try { await navigator.clipboard.writeText(value); setNotice('Copied to clipboard') }
    catch { setError('Clipboard is unavailable in this window') }
  }

  async function saveAddress() {
    if (!id || busy || !canWrite || !addressReview) return
    setBusy(true); setError(''); setNotice('')
    try {
      const address = await emailApi.addAddress(id,zone.id,addressReview)
      setNotice(address.verified ? 'Forwarding address is verified.' : 'Open the verification email from Cloudflare, then refresh.')
      setAddressDraft('')
    } catch (problem) { setError(errorText(problem)) }
    finally { setBusy(false); setAddressReview(''); setDestination(''); setAddressPage(1); setRevision(value=>value+1) }
  }

  if (typeof data === 'string') return <p className="notice" role="alert">{t(data)} <Button onClick={() => setRevision(value => value+1)}>{t('Retry')}</Button></p>
  if (!data) return <div aria-busy="true"><p>{t('Loading email rules…')}</p>{error && <p role="alert">{t(error)}</p>}</div>
  const addresses = 'Ok' in data.addresses ? data.addresses.Ok : undefined
  const destination = addresses?.items.find(item => item.id === destinationId && item.verified)
  const routeEnabled = 'Ok' in data.status && data.status.Ok.enabled
  const catchAll = 'Ok' in data.catch_all ? data.catch_all.Ok : undefined
  const editableCatchAll = catchAll && catchAll.actions.length === 1 && ['drop','forward'].includes(catchAll.actions[0].type)
    && catchAll.matchers.length === 1 && catchAll.matchers[0].type === 'all' && typeof catchAll.enabled === 'boolean'
    && (catchAll.source == null || catchAll.source === 'api')
  const ruleList = 'Ok' in data.rules ? data.rules.Ok : undefined
  const locked = busy || !!pending || !!addressReview

  const review = pending && <div className="notice" role="group" aria-label={t('Review change')}>
      <p>{pending.operation === 'createAlias'
        ? t('Forward {alias} to {destination}?',{alias:pending.alias,destination:destination?.email ?? ''})
        : pending.operation === 'catchAll'
          ? t('Change catch-all to {action} ({state})?',{action:pending.destinationId ? destination?.email ?? '' : t('Drop'),state:t(pending.enabled ? 'Enabled' : 'Disabled')})
          : pending.operation === 'deleteRule'
            ? t('Delete the forwarding rule for {alias}? Future mail will follow other matching rules, if any.',{alias:pending.expected.matchers[0].value ?? ''})
            : t('Change forwarding for {alias} to {destination} ({state})?', {
              alias:pending.expected.matchers[0].value ?? '',
              destination:pending.destinationId ? destination?.email ?? '' : pending.expected.actions[0].value?.[0] ?? '',
              state:t(pending.enabled ? 'Enabled' : 'Disabled'),
            })}</p>
      <Button variant={pending.operation === 'deleteRule' ? 'danger' : 'default'} disabled={busy} onClick={() => void change()}>{t('Confirm')}</Button>
      <Button disabled={busy} onClick={() => setPending(undefined)}>{t('Cancel')}</Button>
    </div>


  return <div className="stack">
    <div className="actions">
      {'Ok' in data.status ? <span className="tag">{t(routeEnabled ? 'Enabled' : 'Disabled')}{data.status.Ok.status && ` · ${t(data.status.Ok.status)}`}</span>
        : <span role="alert">{t(data.status.Err.message)}</span>}
      <Button disabled={locked} onClick={() => {setCatchEdit(undefined); setRevision(value => value+1)}}><RotateCcw size={15}/>{t('Refresh')}</Button>
    </div>
    <div className="stack">
      <h3>{t('Forwarding addresses')}</h3>
      {addresses?.items.map(address => <div className="record" key={address.id}>
        <span className="record-name">{address.email}</span><span className="tag">{t(address.verified ? 'Verified' : 'Pending verification')}</span>
      </div>)}
      {(!canWrite || !routeEnabled) && addresses && <PageButtons page={addressPage} last={addresses.totalPages} count={addresses.items.length} disabled={locked} change={setAddressPage}/>}
      {id && canWrite && <form className="actions" onSubmit={event => {event.preventDefault(); if (!locked) setAddressReview(addressDraft.trim())}}>
        <label>{t('New forwarding address')}<input type="email" required maxLength={254} value={addressDraft} disabled={locked} onChange={event=>setAddressDraft(event.target.value)}/></label>
        <Button type="submit" disabled={locked}>{t('Review change')}</Button>
      </form>}
      {addressReview && <div className="notice">
        <p>{t('Ask Cloudflare to send a verification email to {email}?', {email:addressReview})}</p>
        <Button variant="default" disabled={busy} onClick={()=>void saveAddress()}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>setAddressReview('')}>{t('Cancel')}</Button>
      </div>}
    </div>
    {canWrite && routeEnabled && <div className="stack">
      {addresses ? <>
        <label className="inline-label">{t('Verified forwarding address')}<select value={destinationId} disabled={locked}
          onChange={event => setDestination(event.target.value)}>
          <option value="">{t('Choose a verified forwarding address.')}</option>
          {addresses.items.filter(address => address.verified).map(address => <option key={address.id} value={address.id}>{address.email}</option>)}
        </select></label>
        <PageButtons page={addressPage} last={addresses.totalPages} count={addresses.items.length} disabled={locked} change={next => {setDestination(''); setAddressPage(next)}}/>
        {!addresses.items.some(address=>address.verified) && <p className="muted">{t('Verify a destination in Cloudflare to forward mail.')}</p>}
      </> : 'Err' in data.addresses && <p role="alert">{t(data.addresses.Err.message)}</p>}
      <form className="actions" onSubmit={event => {
        event.preventDefault()
        if (destination && !locked) {
          setError(''); setNotice(''); setCatchEdit(undefined)
          setPending({operation:'createAlias',alias:named ? aliasName.trim() + '@' + zone.name : newAlias(zone.name,prefix),destinationId:destination.id,named})
        }
      }}>
        <label className="inline-label"><input type="checkbox" checked={named} disabled={locked} onChange={event=>setNamed(event.target.checked)}/>{t('Choose an exact alias')}</label>
        {named ? <label>{t('Alias before @')}<input pattern="[A-Za-z0-9_+\-]+(\.[A-Za-z0-9_+\-]+)*" required maxLength={64} value={aliasName} disabled={locked} onChange={event=>setAliasName(event.target.value)}/></label>
          : <label>{t('Alias prefix')}<input maxLength={24} value={prefix} disabled={locked} onChange={event=>setPrefix(event.target.value)}/></label>}
        <Button variant="default" type="submit" disabled={!destination || locked}>{t(named ? 'Review alias' : 'Generate alias')}</Button>
      </form>
    </div>}
    <h3>{t('Catch-all')}</h3>
    {catchAll ? <>
      <RuleSummary rule={catchAll}/>
      {canWrite && routeEnabled && editableCatchAll && !catchEdit && <div>
        <Button disabled={locked} onClick={() => setCatchEdit({enabled:catchAll.enabled === true, forward:catchAll.actions[0].type === 'forward'})}>{t('Edit catch-all')}</Button>
      </div>}
      {canWrite && !editableCatchAll && <p className="muted">{t('Manage this catch-all rule in Cloudflare.')}</p>}
      {catchEdit && editableCatchAll && <form className="stack" onSubmit={event => {
        event.preventDefault()
        if (locked || (catchEdit.forward && !destination)) return
        setError(''); setNotice('')
        setPending({operation:'catchAll',expected:catchAll,enabled:catchEdit.enabled,destinationId:catchEdit.forward ? destination!.id : null})
      }}>
        <label className="inline-label"><input type="checkbox" checked={catchEdit.enabled} disabled={locked} onChange={event => setCatchEdit({...catchEdit,enabled:event.target.checked})}/>{t('Enable catch-all')}</label>
        <label className="inline-label">{t('Action')}<select disabled={locked} value={catchEdit.forward ? 'forward' : 'drop'} onChange={event => setCatchEdit({...catchEdit,forward:event.target.value === 'forward'})}>
          <option value="drop">{t('Drop')}</option><option value="forward">{t('Forward')}</option>
        </select></label>
        {catchEdit.forward && !destination && <small>{t('Choose a verified forwarding address.')}</small>}
        <div className="actions"><Button type="submit" variant="default" disabled={locked || (catchEdit.forward && !destination)}>{t('Review change')}</Button>
          <Button disabled={locked} onClick={() => setCatchEdit(undefined)}>{t('Cancel')}</Button></div>
      </form>}
    </> : 'Err' in data.catch_all && <p role="alert">{t(data.catch_all.Err.message)}</p>}
    {pending && (pending.operation === 'catchAll' || pending.operation === 'createAlias') && review}
    {error && <p role="alert">{t(error)}</p>}
    {notice && <p className="notice" role="status">{t(notice)} {notice.includes('@') && <Button onClick={() => void copy(notice)}>{t('Copy')}</Button>}</p>}
    <h3>{t('Forwarding and Worker rules')}</h3>
    <small>{t('An Email Worker rule shows routing configuration only.')}</small>
    {ruleList ? <>
      {ruleList.items.map((rule,index) => <div key={rule.id ?? index}>
        <RuleSummary rule={rule}/>
        {canWrite && routeEnabled && canEditForwardingRule(rule,zone.name) && <div className="actions">
          <Button disabled={locked} onClick={()=>{setCatchEdit(undefined);setPending({operation:'updateRule',expected:rule,enabled:!rule.enabled,destinationId:null})}}>{t(rule.enabled ? 'Disable rule' : 'Enable rule')}</Button>
          <Button disabled={locked || !destination || destination.email === rule.actions[0].value?.[0]} onClick={()=>{setCatchEdit(undefined);setPending({operation:'updateRule',expected:rule,enabled:rule.enabled === true,destinationId:destination!.id})}}>{t('Use selected forwarding address')}</Button>
          <Button variant="danger" disabled={locked} onClick={()=>{setCatchEdit(undefined);setPending({operation:'deleteRule',expected:rule})}}>{t('Delete forwarding rule')}</Button>
        </div>}
        {(pending?.operation === 'updateRule' || pending?.operation === 'deleteRule') && pending.expected.id === rule.id && review}
      </div>)}
      {!ruleList.items.length && <p>{t('No email rules returned.')}</p>}
      <PageButtons page={page} last={ruleList.totalPages} count={ruleList.items.length} disabled={locked} change={setPage}/>
    </> : 'Err' in data.rules && <p role="alert">{t(data.rules.Err.message)}</p>}
  </div>
}
