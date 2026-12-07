import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { storageApi, type R2BucketChange, type R2Class } from '../../model/storage'
import { useProviderQuery } from '../../model/useProviderQuery'
import { R2BucketCors } from './R2BucketCors'

const namePattern=/^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$/
type Draft = Exclude<R2BucketChange,{operation:'remove'}> | Omit<Extract<R2BucketChange,{operation:'remove'}>,'confirmedName'>

export function R2Buckets({id,canWrite,inUse,onOpen,onRemoved}:{
  id:string;canWrite:boolean;inUse:boolean;onOpen?:(bucket:string)=>void;onRemoved:(bucket:string)=>void
}) {
  const {t}=useLanguage()
  const [opened,setOpened]=useState(false)
  const [filter,setFilter]=useState('')
  const [cursors,setCursors]=useState<string[]>([])
  const [newBucket,setNewBucket]=useState(false)
  const [corsBucket,setCorsBucket]=useState('')
  const [draft,setDraft]=useState<Draft>()
  const [confirmedName,setConfirmedName]=useState('')
  const [result,setResult]=useState<{ok:boolean;message:string}>()
  const [busy,setBusy]=useState(false)
  const cursor=cursors[cursors.length-1]
  const load=useCallback(()=>storageApi.buckets(id,cursor,filter),[id,cursor,filter])
  const {data,refresh}=useProviderQuery(opened?load:undefined)
  const editing=canWrite&&!busy&&!inUse&&!corsBucket
  const className=(value:R2Class|null)=>t(value==='InfrequentAccess'?'Infrequent Access':value??'Unknown')
  function review(next:Draft) {setDraft(next);setConfirmedName('');setResult(undefined)}
  async function confirm() {
    if (!editing||!draft||(draft.operation==='remove'&&confirmedName.trim()!==draft.name)) return
    setBusy(true)
    try {
      const change=draft.operation==='remove'?{...draft,confirmedName}:draft
      await storageApi.changeBucket(id,change)
      setResult({ok:true,message:'Cloudflare confirmed the R2 bucket change.'})
      if (draft.operation==='remove') onRemoved(draft.name)
      setNewBucket(false)
    } catch (problem) {setResult({ok:false,message:errorText(problem)})}
    finally {setDraft(undefined);setBusy(false);refresh()}
  }
  return <details className="panel stack" onToggle={event=>{
    const open=event.currentTarget.open
    setOpened(open)
    if (!open&&!busy) {setDraft(undefined);setCorsBucket('');setNewBucket(false);setResult(undefined)}
  }}>
    <summary>{t('R2 buckets')}</summary>
    {opened && <div className="stack">
      <p>{t('Buckets in the default jurisdiction of the connected Cloudflare account.')}</p>
      <form className="actions" onSubmit={event=>{
        event.preventDefault()
        if (busy||draft||corsBucket) return
        setFilter(String(new FormData(event.currentTarget).get('filter')).trim());setCursors([]);refresh()
      }}>
        <label className="inline-label">{t('Bucket name contains')}<input type="search" maxLength={63} name="filter" disabled={busy||!!draft||!!corsBucket}/></label>
        <Button type="submit" disabled={busy||!!draft||!!corsBucket}>{t('Filter buckets')}</Button>
        <Button disabled={busy||!!draft||!!corsBucket} onClick={refresh}>{t('Refresh')}</Button>
      </form>
      {result && <p role={result.ok?'status':'alert'}>{t(result.message)}</p>}
      {canWrite && !newBucket && !draft && <div><Button disabled={!editing} onClick={()=>{setNewBucket(true);setResult(undefined)}}>{t('Create bucket')}</Button></div>}
      {newBucket && !draft && <form className="notice stack" onSubmit={event=>{
        event.preventDefault()
        if (!editing) return
        const form=new FormData(event.currentTarget)
        const name=String(form.get('name')).trim(),storageClass=String(form.get('storageClass')) as R2Class
        if(!namePattern.test(name)) {setResult({ok:false,message:'Enter a valid R2 bucket name.'});return}
        review({operation:'create',name,storageClass})
      }}>
        <label>{t('Bucket name')}<input name="name" minLength={3} maxLength={63} required spellCheck={false} autoCapitalize="none"/></label>
        <label>{t('Default storage class')}<select name="storageClass"><option value="Standard">{t('Standard')}</option><option value="InfrequentAccess">{t('Infrequent Access')}</option></select></label>
        <div className="actions"><Button type="submit" disabled={!editing}>{t('Review new bucket')}</Button><Button onClick={()=>setNewBucket(false)}>{t('Cancel')}</Button></div>
      </form>}
      {draft && <form className="notice stack" onSubmit={event=>{event.preventDefault();void confirm()}}>
        <strong>{draft.name}</strong>
        {draft.operation==='remove' ? <>
          <p>{t('Permanently delete this empty bucket? Existing links and clients that use its name can stop working.')}</p>
          <label>{t('Type {name} to confirm',{name:draft.name})}
            <input value={confirmedName} onChange={event=>setConfirmedName(event.target.value)} maxLength={63} disabled={busy} autoComplete="off" autoCapitalize="none"/>
          </label>
        </> : <>
          <p>{t(draft.operation==='create'?'Create with default storage class {class}?':'Use {class} for new objects? Existing objects keep their storage class.',{class:className(draft.storageClass)})}</p>
          {draft.storageClass==='InfrequentAccess' && <p>{t('Infrequent Access can incur data retrieval charges and has a minimum storage duration.')}</p>}
        </>}
        <div className="actions">
          <Button variant={draft.operation==='remove'?'danger':'default'} type="submit" disabled={!editing||(draft.operation==='remove'&&confirmedName.trim()!==draft.name)}>{t('Confirm bucket change')}</Button>
          <Button disabled={busy} onClick={()=>setDraft(undefined)}>{t('Cancel')}</Button>
        </div>
      </form>}
      {typeof data==='string'?<p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p>
        :!data?<p aria-busy="true">{t('Loading R2 buckets…')}</p>:<>
          {!data.items.length && <p>{t('No R2 buckets returned.')}</p>}
          {data.items.map(row=><div key={row.name}><div className="record">
            <span className="record-name"><strong>{row.name}</strong><small>{[className(row.storageClass),row.location].filter(Boolean).join(' · ')}</small></span>
            {onOpen && <Button disabled={busy||inUse||!!draft} onClick={()=>onOpen(row.name)}>{t('Open bucket')}</Button>}
            <Button disabled={busy||!!draft||!!corsBucket} onClick={()=>setCorsBucket(row.name)}>{t('Bucket CORS')}</Button>
            {canWrite && row.creationDate && <>
              {row.storageClass && <Button disabled={!editing||!!draft} onClick={()=>{
                if(row.creationDate&&row.storageClass) review({operation:'setClass',name:row.name,createdAt:row.creationDate,previous:row.storageClass,storageClass:row.storageClass==='Standard'?'InfrequentAccess':'Standard'})
              }}>{t('Change storage class')}</Button>}
              <Button variant="danger" disabled={!editing||!!draft} onClick={()=>{
                if(row.creationDate) review({operation:'remove',name:row.name,createdAt:row.creationDate})
              }}>{t('Delete empty bucket')}</Button>
            </>}
          </div>
            {corsBucket===row.name&&<R2BucketCors id={id} bucket={row.name} canWrite={canWrite&&!inUse} onClose={()=>setCorsBucket('')}/>}
          </div>)}
          {(cursors.length>0||data.cursor) && <div className="actions">
            <Button disabled={busy||!!draft||!!corsBucket||!cursors.length} onClick={()=>setCursors(list=>list.slice(0,-1))}>{t('Previous')}</Button>
            <Button disabled={busy||!!draft||!!corsBucket||!data.cursor} onClick={()=>{if(data.cursor&&!cursors.includes(data.cursor))setCursors([...cursors,data.cursor])}}>{t('Next')}</Button>
          </div>}
        </>}
    </div>}
  </details>
}
