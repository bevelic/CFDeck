import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Pagination } from '../../components/Pagination'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { useProviderQuery } from '../../model/useProviderQuery'
import { trustApi, type AccessAppChange, type ManagedAccessApp, type PolicyLink } from '../../model/zeroTrust'

export function ManageAccessApp({id,app,appName,onChanged}: {id:string;app:string;appName:string;onChanged:()=>void}) {
  const {t}=useLanguage()
  const [mode,setMode]=useState<'edit'|'remove'>()
  const [error,setError]=useState('')
  const [confirmed,setConfirmed]=useState('')
  const [busy,setBusy]=useState(false)
  const load=useCallback(()=>trustApi.managedApp(id,app,mode==='remove'),[id,app,mode])
  const {data,refresh}=useProviderQuery(mode?load:undefined)
  const snapshot=data&&typeof data!=='string'?data:undefined
  async function remove() {
    if (!snapshot||busy||!confirmed||confirmed!==snapshot.name) return
    setBusy(true);setError('')
    try {await trustApi.changeAccessApp(id,{operation:'remove',app,fingerprint:snapshot.fingerprint,confirmedName:confirmed});onChanged()}
    catch (problem) {setError(errorText(problem));setMode(undefined);setConfirmed('')}
    finally {setBusy(false)}
  }
  return <div className="stack">
    {error && <p role="alert">{t(error)}</p>}
    {!mode && <div className="actions"><Button onClick={()=>{setError('');setMode('edit')}}>{t('Edit Access app')}</Button>
      <Button variant="danger" onClick={()=>{setError('');setMode('remove')}}>{t('Review Access app deletion')}</Button></div>}
    {mode && (!data ? <p aria-busy="true">{t('Loading application settings…')}</p> : typeof data==='string' ?
      <div className="actions"><p role="alert">{t(data)}</p><Button onClick={refresh}>{t('Retry')}</Button><Button onClick={()=>setMode(undefined)}>{t('Cancel')}</Button></div> : null)}
    {snapshot && mode==='edit' && <AccessAppEditor id={id} app={app} snapshot={snapshot} onClose={()=>setMode(undefined)} onChanged={onChanged}/>}
    {snapshot && mode==='remove' && <form className="notice stack" onSubmit={event=>{event.preventDefault();void remove()}}>
      <p>{t('Deleting {name} removes its Cloudflare Access protection. The hostname and its DNS records remain.',{name:snapshot.name||appName})}</p>
      <label>{t('Type {name} to confirm deletion.',{name:snapshot.name})}<input value={confirmed} onChange={event=>setConfirmed(event.target.value)} required disabled={busy} autoComplete="off"/></label>
      <div className="actions"><Button type="submit" variant="danger" disabled={busy||!confirmed||confirmed!==snapshot.name}>{t('Delete Access app')}</Button>
        <Button disabled={busy} onClick={()=>{setMode(undefined);setConfirmed('')}}>{t('Cancel')}</Button></div>
    </form>}
  </div>
}

export function AccessAppEditor({id,app,snapshot,onChanged,onClose}: {id:string;app?:string;snapshot?:ManagedAccessApp;onChanged:()=>void;onClose:()=>void}) {
  const {t}=useLanguage()
  const [links,setLinks]=useState(snapshot?.policies??[])
  const [changeLinks,setChangeLinks]=useState(!snapshot)
  const [changeHosts,setChangeHosts]=useState(!snapshot)
  const [pending,setPending]=useState<AccessAppChange>()
  const [error,setError]=useState('')
  const [busy,setBusy]=useState(false)
  async function save() {
    if (!pending||busy) return
    setBusy(true);setError('')
    try {await trustApi.changeAccessApp(id,pending);onChanged()}
    catch (problem) {setError(errorText(problem));setPending(undefined)}
    finally {setBusy(false)}
  }
  return <div className="stack">
    {error && <p role="alert">{t(error)}</p>}
    <form className="notice stack" onSubmit={event=>{
      event.preventDefault()
      const form=new FormData(event.currentTarget),name=String(form.get('name')??'').trim(),hours=String(form.get('hours')??'')
      const hosts=changeHosts?String(form.get('hosts')??'').split(/[\n,]+/).map(host=>host.trim()).filter(Boolean):null
      if (!name || (changeHosts&&!hosts?.length) || (changeLinks&&!links.length)) return
      const input={name,sessionHours:hours?Number(hours):null,hosts,reusablePolicies:changeLinks?links.map(link=>link.id):null}
      setError('');setPending(app&&snapshot?{operation:'edit',app,fingerprint:snapshot.fingerprint,input}:{operation:'create',input})
    }}>
      <fieldset className="stack" disabled={!!pending||busy}>
        <legend>{t(snapshot?'Edit Access app':'Create self-hosted Access app')}</legend>
        <label>{t('Application name')}<input name="name" defaultValue={snapshot?.name} required maxLength={256}/></label>
        <label>{t('Session duration in hours')}<input name="hours" type="number" step="1" min={1} max={168} defaultValue={snapshot?'':24}
          placeholder={snapshot?.sessionDuration||'24h'}/></label>
        {snapshot && <p className="muted">{t('Leave the duration blank to keep the current setting.')}</p>}
        {snapshot?.publicHosts && <label className="inline-label"><input type="checkbox" checked={changeHosts} onChange={event=>setChangeHosts(event.target.checked)}/>{t('Change public hostnames')}</label>}
        {snapshot && !snapshot.publicHosts && <p className="muted">{t('Manage private, wildcard, or path-based destinations in Cloudflare.')}</p>}
        {changeHosts && <label>{t('Public hostnames, one per line. The first is the primary hostname.')}
          <textarea name="hosts" defaultValue={snapshot?.publicHosts?.join('\n')} rows={3} required maxLength={5120} placeholder="app.example.com"/>
        </label>}
        {snapshot?.canReplaceLinks && <label className="inline-label"><input type="checkbox" checked={changeLinks} onChange={event=>setChangeLinks(event.target.checked)}/>{t('Change linked policies and their order')}</label>}
        {snapshot && !snapshot.canReplaceLinks && <p className="muted">{t('This app has policies of its own. CFDeck keeps them in their current order when editing the app.')}</p>}
        {changeLinks?<PolicyPicker id={id} links={links} onChange={setLinks}/> : !!links.length && <ol>{links.map(link=><li key={link.id}>{link.name}</li>)}</ol>}
        <div className="actions"><Button type="submit" disabled={changeLinks&&!links.length}>{t('Review Access app change')}</Button>
          <Button onClick={onClose}>{t('Cancel')}</Button></div>
      </fieldset>
    </form>
    {pending && pending.operation!=='remove' && <div className="notice stack">
      <p>{t('Save the Access app {name}? Changes to hostnames or policies can grant or block access immediately.',{name:pending.input.name})}</p>
      {changeLinks && <ol>{links.map(link=><li key={link.id}>{link.name}</li>)}</ol>}
      <div className="actions"><Button disabled={busy} onClick={()=>void save()}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>setPending(undefined)}>{t('Cancel')}</Button></div>
    </div>}
  </div>
}

function PolicyPicker({id,links,onChange}: {id:string;links:PolicyLink[];onChange:(value:PolicyLink[])=>void}) {
  const {t}=useLanguage()
  const [page,setPage]=useState(1)
  const [choice,setChoice]=useState('')
  const load=useCallback(()=>trustApi.reusablePolicies(id,page),[id,page])
  const {data,refresh}=useProviderQuery(load)
  const rows=data&&typeof data!=='string'?data.items.filter(row=>!links.some(link=>link.id===row.id)):[]
  function move(index:number,offset:number) {
    const next=[...links],dest=index+offset
    if (dest<0||dest>=next.length) return
    const moved=next[index]
    next[index]=next[dest];next[dest]=moved;onChange(next)
  }
  return <div className="stack">
    <p>{t('Linked policies are listed in order. Choose at least one reusable policy.')}</p>
    {links.map((row,index)=><div key={row.id} className="record"><span className="record-name">{index+1}. {row.name}</span>
      <div className="actions"><Button disabled={index===0} onClick={()=>move(index,-1)}>{t('Move earlier')}</Button>
        <Button disabled={index===links.length-1} onClick={()=>move(index,1)}>{t('Move later')}</Button>
        <Button onClick={()=>onChange(links.filter(link=>link.id!==row.id))}>{t('Unlink policy')}</Button></div>
    </div>)}
    <div className="actions"><label>{t('Reusable policy')}<select value={choice} onChange={event=>setChoice(event.target.value)}>
      <option value="">{t('Select a policy')}</option>{rows.map(row=><option key={row.id} value={row.id}>{row.name}</option>)}
    </select></label><Button disabled={!rows.some(row=>row.id===choice)||links.length>=25} onClick={()=>{
      const chosen=rows.find(row=>row.id===choice)
      if (chosen) {onChange([...links,{id:chosen.id,name:chosen.name,reusable:true}]);setChoice('')}
    }}>{t('Link policy')}</Button></div>
    {typeof data==='string'?<p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p>:!data?<p aria-busy="true">{t('Loading Access policies…')}</p>:
      <><Pagination page={page} total={data.totalPages} count={data.items.length} onPage={value=>{setChoice('');setPage(value)}}/>
        {!data.items.length&&<p>{t('Create a policy in Reusable Access policies first.')}</p>}</>}
  </div>
}
