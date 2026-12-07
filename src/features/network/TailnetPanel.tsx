import { useCallback, useEffect, useState } from 'react'
import { Copy, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { SwipeRow } from '../../components/SwipeRow'
import { errorText, providerLabels, type Profile } from '../../model/live'
import { exitRoutes, exitState, sampleDevices, sampleRoutes, tailnetApi, type Device, type DeviceChange, type Routes, type TailnetProvider } from '../../model/tailnet'
import { useProviderQuery } from '../../model/useProviderQuery'

type Workspace = {profile: Profile; onSettings: () => void} | {demoApproved: boolean; onDemoChange: (enabled:boolean) => void}

export function TailnetPanel(workspace: Workspace) {
  const {t} = useLanguage()
  const providers = (['tailscale','headscale'] as const).filter(provider =>
    'demoApproved' in workspace || workspace.profile.credentials.some(item => item.provider === provider))
  const [selectedProvider,setProvider] = useState<TailnetProvider>('tailscale')
  const provider = providers.includes(selectedProvider) ? selectedProvider : providers[0]

  return <section className="panel stack">
    <div className="panel-head"><h2>{t('Tailnet devices')}</h2>{'demoApproved' in workspace && <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    {!provider && 'profile' in workspace ? <>
      <p>{t('Connect Tailscale or Headscale in settings.')}</p><Button onClick={workspace.onSettings}>{t('Profile settings')}</Button>
    </> : provider && <>
      <label className="inline-label">{t('Provider')}<select value={provider} onChange={event => setProvider(event.target.value as TailnetProvider)}>
        {providers.map(item => <option key={item} value={item}>{providerLabels[item]}</option>)}
      </select></label>
      <DeviceList key={provider} {...workspace} provider={provider}/>
    </>}
  </section>
}

function DeviceList(workspace: Workspace & {provider: TailnetProvider}) {
  const {t,language} = useLanguage()
  const {provider} = workspace
  const id = 'profile' in workspace ? workspace.profile.id : undefined
  const [result,setResult] = useState<{key:string;data:Device[]|string}>()
  const [revision,setRevision] = useState(0)
  const [selected,setSelected] = useState<{id:string;view:'details'|'routes'}>()
  const [notice,setNotice] = useState('')
  const key = JSON.stringify([id,provider,revision])
  useEffect(() => {
    if (!id) return
    let active = true
    void tailnetApi.devices(id,provider).then(
      data => {if (active) setResult({key,data})},
      problem => {if (active) setResult({key,data:errorText(problem)})})
    return () => {active = false}
  },[id,key,provider])

  const data = 'demoApproved' in workspace ? sampleDevices[provider] : result?.key === key ? result.data : undefined
  function lastSeen(value: string|null) {
    if (!value || !Number.isFinite(Date.parse(value))) return null
    return t('Last seen {date}',{date:new Intl.DateTimeFormat(language,{dateStyle:'medium',timeStyle:'short'}).format(Date.parse(value))})
  }
  async function copy(ip: string) {
    try { await navigator.clipboard.writeText(ip); setNotice('Copied to clipboard') }
    catch { setNotice('Clipboard is unavailable in this window') }
  }
  function toggle(device:string,view:'details'|'routes') {
    setSelected(value=>value?.id===device && value.view===view?undefined:{id:device,view})
  }

  return <div className="stack">
    <div className="actions"><Button onClick={() => setRevision(value => value+1)}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {typeof data === 'string' ? <p className="notice" role="alert">{t(data)}</p>
      : !data ? <p aria-busy="true">{t('Loading network devices…')}</p>
      : <>
        <p className="muted">{t('Online means connected to the control plane. It does not test reachability from this device.')}</p>
        {data.map(device => <div key={device.id}>
          <SwipeRow className="record" onLeft={device.addresses[0] ? () => void copy(device.addresses[0]) : undefined}>
            <span className="record-name"><strong>{device.name}</strong>
              <small>{device.addresses.join(' · ') || t('No IP address reported')}</small>
              {device.online !== true && lastSeen(device.lastSeen) && <small>{lastSeen(device.lastSeen)}</small>}
            </span>
            <span className="tag">{t(device.online === true ? 'Online' : device.online === false ? 'Offline' : 'Unknown')}</span>
            {device.addresses.map(ip => <Button key={ip} aria-label={t('Copy IP {ip}',{ip})} onClick={() => void copy(ip)}><Copy size={14}/>{t(ip.includes(':') ? 'Copy IPv6' : 'Copy IPv4')}</Button>)}
            {id && <Button aria-expanded={selected?.id===device.id && selected.view==='details'} onClick={()=>toggle(device.id,'details')}>{t('Device details')}</Button>}
            <Button aria-expanded={selected?.id===device.id && selected.view==='routes'} onClick={()=>toggle(device.id,'routes')}>{t('Device routes')}</Button>
          </SwipeRow>
          {id && selected?.id===device.id && selected.view==='details' && 'profile' in workspace &&
            <DeviceDetails id={id} device={device.id} provider={provider}
              canWrite={workspace.profile.credentials.some(item=>item.provider===provider && item.allowWrites)}
              onChanged={removed=>{if(removed)setSelected(undefined);setNotice(removed?'Network device removed.':'Network device renamed.');setRevision(value=>value+1)}}/>}
          {selected?.id===device.id && selected.view==='routes' && <DeviceRoutes {...workspace} device={device}/>}
        </div>)}
        {!data.length && <p>{t('No network devices returned.')}</p>}
      </>}
    {notice && <p role="status">{t(notice)}</p>}
  </div>
}

function DeviceDetails({id,device,provider,canWrite,onChanged}: {
  id:string;device:string;provider:TailnetProvider;canWrite:boolean;onChanged:(removed:boolean)=>void
}) {
  const {t,language}=useLanguage()
  const load=useCallback(()=>tailnetApi.device(id,provider,device),[id,provider,device])
  const query=useProviderQuery(load)
  const [review,setReview]=useState<{operation:'remove'}|{operation:'rename';name:string}>()
  const [confirmName,setConfirmName]=useState('')
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const details=typeof query.data==='object'?query.data:undefined
  const timestamp=(value:string|null)=>value && Number.isFinite(Date.parse(value))
    ? new Intl.DateTimeFormat(language,{dateStyle:'medium',timeStyle:'short'}).format(Date.parse(value)) : t('Unknown')
  async function commit() {
    if (!review || !details || !canWrite || busy) return
    const expected={name:details.name,addresses:details.addresses,registeredOn:details.registeredOn}
    if (review.operation==='remove' && confirmName!==expected.name) return
    const change:DeviceChange=review.operation==='remove'?{...review,expected,confirmName}:{...review,expected}
    setBusy(true);setError('')
    try {
      await tailnetApi.changeDevice(id,provider,device,change)
      onChanged(review.operation==='remove')
    } catch (problem) {setError(errorText(problem));query.refresh()}
    finally {setBusy(false);setReview(undefined);setConfirmName('')}
  }
  return <div className="notice stack">
    {error && <p role="alert">{t(error)}</p>}
    {!details ? typeof query.data==='string' ? <div role="alert">{t(query.data)} <Button onClick={query.refresh}>{t('Retry')}</Button></div>
      : <p aria-busy="true">{t('Loading device details…')}</p> : <>
      <div className="record"><span className="record-name"><strong>{details.name}</strong><small>{details.addresses.join(' · ') || t('No IP address reported')}</small></span></div>
      <p>{t('Registered {date}',{date:timestamp(details.registeredOn)})}</p>
      <p>{details.keyExpiryDisabled ? t('Device key expiry is disabled.') : t('Device key expires {date}',{date:timestamp(details.keyExpiresOn)})}</p>
      {(details.os || details.clientVersion) && <p>{[details.os,details.clientVersion].filter(Boolean).join(' · ')}</p>}
      {!!details.tags?.length && <div className="actions">{details.tags.map(tag=><span className="tag" key={tag}>{tag}</span>)}</div>}
      {canWrite && !review && <>
        <form className="actions" onSubmit={event=>{
          event.preventDefault()
          const name=String(new FormData(event.currentTarget).get('name')??'').trim().toLowerCase()
          if (name) {setReview({operation:'rename',name});setError('')}
        }}>
          <label>{t('New device name')}<input name="name" placeholder="home-server" autoComplete="off" maxLength={63} required/></label>
          <Button type="submit">{t('Review device rename')}</Button>
        </form>
        <div className="actions"><Button variant="danger" onClick={()=>{setReview({operation:'remove'});setError('')}}>{t('Remove device')}</Button></div>
      </>}
      {review && <form className="stack" onSubmit={event=>{event.preventDefault();void commit()}}>
        {review.operation==='rename' ? <p>{t('Rename {old} to {next}? This may change its DNS address.',{old:details.name,next:review.name})}</p> : <>
          <p>{t('Remove {device} from the network? Existing connections and any routes through this device may stop. To reconnect, register the device again.',{device:details.name})}</p>
          <label>{t('Type the full device name to confirm removal.')}<input value={confirmName} onChange={event=>setConfirmName(event.target.value)} disabled={busy} autoComplete="off" required/></label>
        </>}
        <div className="actions">
          <Button type="submit" variant={review.operation==='remove'?'danger':'default'} disabled={busy||(review.operation==='remove'&&confirmName!==details.name)}>{t(review.operation==='remove'?'Confirm device removal':'Confirm device rename')}</Button>
          <Button type="button" disabled={busy} onClick={()=>{setConfirmName('');setReview(undefined)}}>{t('Cancel')}</Button>
        </div>
      </form>}
      {!review && <div className="actions"><Button onClick={()=>{setError('');query.refresh()}}>{t('Refresh details')}</Button></div>}
    </>}
  </div>
}

function DeviceRoutes(workspace: Workspace & {provider: TailnetProvider; device: Device}) {
  const {t} = useLanguage()
  const {provider,device} = workspace
  const id = 'profile' in workspace ? workspace.profile.id : undefined
  const canWrite = 'demoApproved' in workspace || workspace.profile.credentials.some(item => item.provider === provider && item.allowWrites)
  const [result,setResult] = useState<{revision:number;data:Routes|string}>()
  const [revision,setRevision] = useState(0)
  const [pending,setPending] = useState<{enabled:boolean;subnet?:string}>()
  const [busy,setBusy] = useState(false)
  const [error,setError] = useState('')
  useEffect(() => {
    if (!id) return
    let active = true
    void tailnetApi.routes(id,provider,device.id).then(
      data => {if (active) setResult({revision,data})},
      problem => {if (active) setResult({revision,data:errorText(problem)})})
    return () => {active = false}
  },[id,provider,device.id,revision])
  const data = 'demoApproved' in workspace ? sampleRoutes(device.id,workspace.demoApproved) : result?.revision === revision ? result.data : undefined
  const routes = data && typeof data !== 'string' ? exitState(data) : undefined
  const subnets = data && typeof data !== 'string'
    ? [...new Set([...(data.advertised ?? []),...(data.approved ?? [])])].filter(route=>!exitRoutes.includes(route))
    : []

  async function change() {
    if (pending === undefined || busy || !canWrite || !data || typeof data === 'string' || !data.approved) return
    setBusy(true); setError('')
    try {
      if ('demoApproved' in workspace) workspace.onDemoChange(pending.enabled)
      else setResult({revision,data:await tailnetApi.change(workspace.profile.id,provider,device.id,data.approved,pending.enabled,pending.subnet)})
    } catch(problem) {
      const kind = typeof problem === 'object' && problem && 'kind' in problem ? String(problem.kind) : 'response'
      setError(['network','timeout','upstream','response','response_size','unknown_outcome'].includes(kind)
        ? 'The provider did not confirm the route change. Refresh the device before retrying.' : errorText(problem))
      setRevision(value => value+1)
    } finally { setBusy(false); setPending(undefined) }
  }

  return <div className="notice">
    {!data ? <span aria-busy="true">{t('Loading exit routes…')}</span>
      : typeof data === 'string' ? <span role="alert">{t(data)}</span>
      : routes && <>
        <span>{t('Advertised defaults: {routes}',{routes: data.advertised ? routes.advertised.join(', ') || t('None') : t('Unknown')})}</span>
        <span>{t('Approved defaults: {routes}',{routes:data.approved ? routes.approved.join(', ') || t('None') : t('Unknown')})}</span>
        {canWrite && routes.known && (routes.advertised.length > 0 || routes.approved.length > 0) && pending === undefined &&
          <Button onClick={() => setPending({enabled:!routes.approved.length})}>{t(routes.approved.length ? 'Revoke route' : 'Approve route')}</Button>}
        {typeof data !== 'string' && subnets.map(subnet=>{
          const approved=data.approved?.includes(subnet)
          const advertised=data.advertised?.includes(subnet)
          return <div className="record" key={subnet}>
            <span className="record-name"><strong>{subnet}</strong>
              <small>{t(advertised === undefined ? 'Unknown' : advertised ? 'Advertised subnet' : 'Not advertised')}</small>
            </span><span className="tag">{t(approved === undefined ? 'Unknown' : approved ? 'Approved' : 'Not approved')}</span>
            {id && canWrite && routes.known && (approved || advertised) &&
              <Button disabled={busy || !!pending} onClick={()=>setPending({enabled:!approved,subnet})}>{t(approved ? 'Revoke route' : 'Approve route')}</Button>}
          </div>
        })}
      </>}
    {pending !== undefined ? <>
      <span>{pending.subnet ? t(pending.enabled ? 'Approve subnet {subnet} for {name}?' : 'Revoke subnet {subnet} for {name}? This may interrupt traffic.',{name:device.name,subnet:pending.subnet})
        : t(pending.enabled ? 'Approve advertised exit routes for {name}?' : 'Revoke all exit routes for {name}?',{name:device.name})}</span>
      <Button variant={pending.enabled ? 'default' : 'danger'} disabled={busy} onClick={() => void change()}>{t('Confirm')}</Button>
      <Button disabled={busy} onClick={() => setPending(undefined)}>{t('Cancel')}</Button>
    </> : <Button disabled={busy} onClick={() => {setError(''); setRevision(value => value+1)}}>{t('Refresh')}</Button>}
    {error && <span role="alert">{t(error)}</span>}
    <small>{t('Choose the exit node for this device in its native VPN app.')}</small>
  </div>
}
