import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { useProviderQuery } from '../../model/useProviderQuery'
import { trustApi, type NetworkChange, type VirtualNetwork } from '../../model/zeroTrust'

export function NetworkPicker({id, keep=false}: {id:string;keep?:boolean}) {
  const {t}=useLanguage()
  const [page,setPage]=useState(1)
  const [chosen,setChosen]=useState<VirtualNetwork>()
  const load=useCallback(()=>trustApi.virtualNetworks(id,page),[id,page])
  const query=useProviderQuery(load)
  const rows=query.data
  const items=rows && typeof rows!=='string' ? rows.items : []
  return <div className="stack">
    <label>{t('Virtual network')}
      <select name="network" value={chosen?.id ?? ''} onChange={event=>setChosen(items.find(row=>row.id===event.target.value))}>
        <option value="">{t(keep?'Keep current virtual network':'Use the default virtual network')}</option>
        {chosen && !items.some(row=>row.id===chosen.id) && <option value={chosen.id}>{chosen.name}</option>}
        {items.map(row=><option key={row.id} value={row.id}>{row.name}</option>)}
      </select>
    </label>
    {typeof rows==='string' ? <p role="alert">{t(rows)} <Button type="button" onClick={query.refresh}>{t('Retry')}</Button></p>
      : !rows ? <p aria-busy="true">{t('Loading virtual networks…')}</p>
        : <Pagination page={page} total={rows.totalPages} count={rows.items.length} onPage={setPage}/>}
  </div>
}

export function VirtualNetworks({id,canWrite}: {id:string;canWrite:boolean}) {
  const {t}=useLanguage()
  const [open,setOpen]=useState(false)
  const [page,setPage]=useState(1)
  const [editing,setEditing]=useState<VirtualNetwork|'new'>()
  const [defaultTarget,setDefaultTarget]=useState<VirtualNetwork>()
  const [pending,setPending]=useState<NetworkChange>()
  const [busy,setBusy]=useState(false)
  const [notice,setNotice]=useState('')
  const [error,setError]=useState('')
  const load=useCallback(()=>trustApi.virtualNetworks(id,page),[id,page])
  const loadDefault=useCallback(()=>trustApi.virtualNetworks(id,1,true),[id])
  const query=useProviderQuery(open?load:undefined)
  const defaultQuery=useProviderQuery(defaultTarget?loadDefault:undefined)
  const list=query.data
  const mappings=defaultQuery.data
  const current=mappings && typeof mappings!=='string' && mappings.items.length===1 && mappings.items[0].isDefaultNetwork
    ? mappings.items[0] : undefined
  const locked=busy || !!editing || !!pending || !!defaultTarget
  const reset=()=>{setError('');setNotice('')}
  async function submit(change:NetworkChange) {
    if (!canWrite || busy) return
    setBusy(true);reset()
    try {
      await trustApi.changeNetwork(id,change)
      setEditing(undefined);setPending(undefined);setDefaultTarget(undefined)
      setNotice('Virtual network change confirmed.')
      if (list && typeof list!=='string' && change.operation==='remove' && list.items.length===1 && page>1) setPage(page-1)
      else query.refresh()
    } catch (problem) {
      setEditing(undefined);setPending(undefined);setDefaultTarget(undefined)
      setError(errorText(problem));query.refresh()
    } finally {setBusy(false)}
  }
  return <details className="panel stack" onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t('Virtual networks')}</summary>
    {open && <div className="stack">
      <p className="muted">{t('Virtual networks keep overlapping private address ranges separate.')}</p>
      {error && <p role="alert">{t(error)}</p>}{notice && <p role="status">{t(notice)}</p>}
      {typeof list==='string' ? <p role="alert">{t(list)} <Button onClick={query.refresh}>{t('Retry')}</Button></p>
        : !list ? <p aria-busy="true">{t('Loading virtual networks…')}</p>
          : <>
            {list.items.map(row=><div className="record" key={row.id}>
              <span className="record-name"><strong>{row.name}</strong>{row.comment && <small>{row.comment}</small>}</span>
              {row.isDefaultNetwork && <span className="tag">{t('Default virtual network')}</span>}
              {canWrite && <div className="actions">
                <Button disabled={locked} onClick={()=>{reset();setEditing(row)}}>{t('Edit virtual network')}</Button>
                {!row.isDefaultNetwork && <>
                  <Button disabled={locked} onClick={()=>{reset();setDefaultTarget(row)}}>{t('Set as default')}</Button>
                  <Button variant="danger" disabled={locked} onClick={()=>{reset();setPending({operation:'remove',expected:row})}}>{t('Delete virtual network')}</Button>
                </>}
              </div>}
            </div>)}
            {!list.items.length && <p>{t('No virtual networks returned.')}</p>}
            <Pagination page={page} total={list.totalPages} count={list.items.length} onPage={next=>{if (!locked) {setPage(next);reset()}}}/>
          </>}
      {canWrite && !locked && <div><Button onClick={()=>{reset();setEditing('new')}}>{t('Create virtual network')}</Button></div>}
      {editing && <form className="notice stack" onSubmit={event=>{
        event.preventDefault()
        const data=new FormData(event.currentTarget)
        const name=String(data.get('name')).trim(), comment=String(data.get('comment')).trim()
        if (name) void submit(editing==='new'?{operation:'create',name,comment}:{operation:'edit',expected:editing,name,comment})
      }}>
        <label>{t('Virtual network name')}<input name="name" defaultValue={editing==='new'?'':editing.name} required maxLength={256} disabled={busy}/></label>
        <label>{t('Route comment')}<input name="comment" defaultValue={editing==='new'?'':editing.comment} maxLength={256} disabled={busy}/></label>
        <div className="actions"><Button type="submit" disabled={busy}>{t('Save')}</Button>
          <Button type="button" disabled={busy} onClick={()=>setEditing(undefined)}>{t('Cancel')}</Button></div>
      </form>}
      {pending?.operation==='remove' && <div className="notice stack">
        <p>{t('Delete {name}? Move or remove its CIDR routes first.',{name:pending.expected.name})}</p>
        <div className="actions"><Button variant="danger" disabled={busy} onClick={()=>void submit(pending)}>{t('Confirm')}</Button>
          <Button disabled={busy} onClick={()=>setPending(undefined)}>{t('Cancel')}</Button></div>
      </div>}
      {defaultTarget && <div className="notice stack">
        {current ? <p>{t('Change the account default from {old} to {name}? Devices using the default network may reach different routes.',{old:current.name,name:defaultTarget.name})}</p>
          : <p role="status">{t(typeof mappings==='string'?mappings:mappings?'Could not verify the current default virtual network.':'Loading virtual networks…')}</p>}
        <div className="actions"><Button disabled={busy || !current || current.id===defaultTarget.id} onClick={()=>{
          if (current) void submit({operation:'makeDefault',expected:defaultTarget,formerDefault:current.id})
        }}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>setDefaultTarget(undefined)}>{t('Cancel')}</Button></div>
      </div>}
    </div>}
  </details>
}
