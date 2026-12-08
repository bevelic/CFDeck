import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { dnsApi } from '../../model/dns'
import { errorText } from '../../model/live'
import { trustApi, type BindingChange } from '../../model/zeroTrust'
import type { Zone } from '../../model/types'
import { useProviderQuery } from '../../model/useProviderQuery'

export function TunnelDnsBinding({id,tunnel,hostnames,canWrite}: {id:string;tunnel:string;hostnames:string[];canWrite:boolean}) {
  const {t}=useLanguage()
  const [open,setOpen]=useState(false)
  return <details className="stack" onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t('Public DNS binding')}</summary>
    {open && <BindingLookup id={id} tunnel={tunnel} hostnames={hostnames} canWrite={canWrite}/>}
  </details>
}

function BindingLookup({id,tunnel,hostnames,canWrite}: {id:string;tunnel:string;hostnames:string[];canWrite:boolean}) {
  const {t}=useLanguage()
  const [page,setPage]=useState(1)
  const [zone,setZone]=useState<Zone>()
  const [host,setHost]=useState('')
  const [selection,setSelection]=useState<{zone:string;host:string;count:number}>()
  const load=useCallback(()=>dnsApi.zones(id,page,'tunnel'),[id,page])
  const {data,refresh}=useProviderQuery(load)
  const rows=data && typeof data!=='string'?data.items:[]
  return <div className="stack">
    <p className="muted">{t('A proxied CNAME publishes the hostname through this tunnel. DNS changes are separate from ingress and Access.')}</p>
    <form className="actions" onSubmit={event=>{
      event.preventDefault()
      if (zone && host.trim()) setSelection(old=>({zone:zone.id,host:host.trim(),count:(old?.count??0)+1}))
    }}>
      <label>{t('DNS zone')}<select required value={zone?.id??''} onChange={event=>{
        setZone(rows.find(item=>item.id===event.target.value));setSelection(undefined)
      }}>
        <option value="">{t('Select a DNS zone')}</option>
        {zone && !rows.some(item=>item.id===zone.id) && <option value={zone.id}>{zone.name}</option>}
        {rows.map(item=><option key={item.id} value={item.id}>{item.name}</option>)}
      </select></label>
      <label>{t('Public hostname')}<input value={host} list={`tunnel-hostnames-${tunnel}`} required maxLength={253} placeholder="app.example.com"
        onChange={event=>{setHost(event.target.value);setSelection(undefined)}}/>
        <datalist id={`tunnel-hostnames-${tunnel}`}>{hostnames.map(value=><option key={value} value={value}/>)}</datalist>
      </label>
      <Button type="submit" disabled={!zone || !host.trim()}>{t('Check DNS binding')}</Button>
    </form>
    {typeof data==='string' ? <p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p>: !data ? <p aria-busy="true">{t('Loading zones…')}</p> :
      <Pagination page={page} total={data.totalPages} count={rows.length} onPage={setPage}/>}
    {selection && <BindingStatus key={selection.count} id={id} tunnel={tunnel} zone={selection.zone} hostname={selection.host} canWrite={canWrite}/>}
  </div>
}

function BindingStatus({id,tunnel,zone,hostname,canWrite}: {id:string;tunnel:string;zone:string;hostname:string;canWrite:boolean}) {
  const {t}=useLanguage()
  const load=useCallback(()=>trustApi.binding(id,tunnel,zone,hostname),[id,tunnel,zone,hostname])
  const {data,refresh}=useProviderQuery(load)
  const [pending,setPending]=useState<BindingChange>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [note,setNote]=useState('')
  const [checked,setChecked]=useState(false)
  async function change() {
    if (!canWrite||!pending||busy||typeof data==='string'||!data) return
    const allowWithoutIngress=pending.operation==='create' && data.ingressConfirmed!==true && checked
    if (pending.operation==='create' && data.ingressConfirmed!==true && !allowWithoutIngress) return
    setBusy(true);setError('');setNote('')
    try {
      await trustApi.changeBinding(id,tunnel,zone,hostname,pending.operation==='create'?{...pending,allowWithoutIngress}:pending)
      setNote('Cloudflare confirmed the DNS binding change.')
    } catch (problem) {setError(errorText(problem))}
    finally {setBusy(false);setPending(undefined);setChecked(false);refresh()}
  }
  if (typeof data==='string') return <p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p>
  if (!data) return <p aria-busy="true">{t('Checking Cloudflare…')}</p>
  const row=data.state
  return <div className="stack">
    <div className="record"><span className="record-name"><strong>{data.hostname}</strong><small>CNAME → {data.target}</small></span>
      <span className="tag">{t(row.state==='bound' ? row.proxied===true?'Proxied':row.proxied===false?'DNS only':'Unknown proxy status' : row.state==='missing'?'No tunnel CNAME':'Another DNS record uses this hostname')}</span>
    </div>
    {note && <p role="status">{t(note)}</p>}{error && <p role="alert">{t(error)}</p>}
    {canWrite && !pending && <div className="actions">
      {row.state==='missing' && <Button onClick={()=>setPending({operation:'create',allowWithoutIngress:false})}>{t('Review publishing hostname')}</Button>}
      {row.state==='bound' && row.revision && <>
        {row.proxied!==true && <Button onClick={()=>setPending({operation:'enableProxy',record:row.id,revision:row.revision!})}>{t('Review enabling DNS proxy')}</Button>}
        <Button variant="danger" onClick={()=>setPending({operation:'remove',record:row.id,revision:row.revision!})}>{t('Review removing tunnel CNAME')}</Button>
      </>}
    </div>}
    {pending && <div className="notice stack">
      <p>{pending.operation==='remove' ? t('Remove the CNAME for {name}? It can interrupt public traffic.',{name:data.hostname})
        : t('Publish {name} through this tunnel? Check the intended access policy first.',{name:data.hostname})}</p>
      {pending.operation==='create' && data.ingressConfirmed!==true && <label className="inline-label">
        <input type="checkbox" checked={checked} onChange={event=>setChecked(event.target.checked)} disabled={busy}/>
        {t('CFDeck could not verify the hostname mapping. I checked the ingress configuration separately.')}
      </label>}
      <div className="actions"><Button variant={pending.operation==='remove'?'danger':'default'} disabled={busy || (pending.operation==='create' && data.ingressConfirmed!==true && !checked)} onClick={()=>void change()}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>{setPending(undefined);setChecked(false)}}>{t('Cancel')}</Button></div>
    </div>}
  </div>
}
