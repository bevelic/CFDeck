import { useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { dnsApi, type DnsBatchChange, type DnsRow } from '../../model/dns'
import { errorText } from '../../model/live'
import type { Zone } from '../../model/types'

const actionNames={remove:'Delete selected records',enableProxy:'Enable proxy for selected records',disableProxy:'Disable proxy for selected records'} as const

export function DnsUtilities({id,zone,rows,canWrite,onUpdated}: {id:string;zone:Zone;rows:DnsRow[];canWrite:boolean;onUpdated:()=>void}) {
  const {t}=useLanguage()
  const [selected,setSelected]=useState<string[]>([])
  const [action,setAction]=useState<DnsBatchChange>('remove')
  const [review,setReview]=useState<DnsRow[]>()
  const [busy,setBusy]=useState(false)
  const [message,setMessage]=useState('')
  const [error,setError]=useState('')
  const [results,setResults]=useState<{row:DnsRow;confirmed:boolean}[]>()
  const selectable=rows.filter(row=>Boolean(row.modifiedOn) && (action==='remove'||row.proxiable===true))
  const chosen=selectable.filter(row=>selected.includes(row.id))
  async function exportZone() {
    if (busy) return
    setBusy(true);setError('');setMessage('')
    try {if(await dnsApi.exportZone(id,zone.id)) setMessage('DNS zone file saved.')}
    catch (problem) {setError(errorText(problem))}
    finally {setBusy(false)}
  }
  async function apply() {
    if (busy||!review||!canWrite) return
    setBusy(true);setError('');setMessage('');setResults(undefined)
    try {
      const changes=await dnsApi.batch(id,zone.id,review.map(row=>({id:row.id,revision:row.modifiedOn!})),action)
      const byId=new Map(changes.map(row=>[row.id,row.confirmed]))
      const final=review.map(row=>({row,confirmed:byId.get(row.id)===true}))
      setResults(final)
      onUpdated()
    } catch (problem) {setError(errorText(problem));onUpdated()}
    finally {setBusy(false);setReview(undefined);setSelected([])}
  }
  return <details className="panel stack">
    <summary>{t('DNS export and batch actions')}</summary>
    <div className="stack">
      <p>{t('Download the Cloudflare BIND zone file. It does not include records managed by Workers.')}</p>
      <div><Button disabled={busy} onClick={()=>void exportZone()}>{t('Export DNS zone')}</Button></div>
      {message&&<p role="status">{t(message)}</p>}{error&&<p role="alert">{t(error)}</p>}
      {canWrite && <>
        <label>{t('Batch action')}<select disabled={busy||!!review} value={action} onChange={event=>{
          const next=event.target.value as DnsBatchChange
          setAction(next);setSelected([]);setResults(undefined)
        }}>{Object.entries(actionNames).map(([value,key])=><option key={value} value={value}>{t(key)}</option>)}</select></label>
        <p>{t('Select up to 25 records from this page. {count} selected.',{count:chosen.length})}</p>
        {!selectable.length&&<p>{t('No eligible records on this page.')}</p>}
        {!review && <div className="stack">
          {selectable.map(row=><label key={row.id} className="inline-label">
            <input type="checkbox" checked={selected.includes(row.id)} disabled={busy||selected.length>=25&&!selected.includes(row.id)} onChange={event=>{
              if (event.target.checked) setSelected(list=>[...list,row.id]);else setSelected(list=>list.filter(id=>id!==row.id))
            }}/><span className="record-name">{row.type} {row.name} <small>{row.content}</small></span>
          </label>)}
          <div><Button disabled={busy||!chosen.length} onClick={()=>{setResults(undefined);setReview(chosen)}}>{t('Review batch action')}</Button></div>
        </div>}
        {review && <div className="notice stack">
          <p>{t(actionNames[action])} · {zone.name}</p>
          <ul>{review.map(row=><li key={row.id}>{row.type} {row.name}{row.content&&` · ${row.content}`}</li>)}</ul>
          <p>{t('Cloudflare applies DNS changes across its network over time. Review each selected record before confirming.')}</p>
          <div className="actions"><Button variant={action==='remove'?'danger':'default'} disabled={busy} onClick={()=>void apply()}>{t('Confirm batch action')}</Button>
            <Button disabled={busy} onClick={()=>setReview(undefined)}>{t('Cancel')}</Button></div>
        </div>}
        {results && <div className="notice stack" role="status"><strong>{t('Batch results')}</strong>
          <ul>{results.map(({row,confirmed})=><li key={row.id}>{row.name} · {row.type}: {t(confirmed?'Confirmed':'Could not verify')}</li>)}</ul>
          {results.some(item=>!item.confirmed)&&<p>{t('Refresh the DNS records before attempting any unverified changes again.')}</p>}
        </div>}
      </>}
    </div>
  </details>
}
