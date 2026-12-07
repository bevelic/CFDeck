import { useEffect, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { changeRedirectDemo, redirectsApi, type Change, type DemoRedirects, type EditVerification, type Redirect, type RedirectItem, type RedirectItems, type RedirectList, type RedirectRule } from '../../model/redirects'

type Props = {profileId: string; writes: boolean} | {demo: DemoRedirects; onDemoChange: (state: DemoRedirects) => void}
type Remote<T> = { key: string; data: T } | { key: string; error: string }
type Confirm = {kind:'remove'; item:RedirectItem; list:RedirectList} | {kind:'delete'; list:RedirectList}
  | {kind:'detach';list:RedirectList;rule:RedirectRule;revision:string}
  | {kind:'edit'; list:RedirectList; item:RedirectItem; next:Redirect; comment:string; revision:string; count:number}
  | {kind:'attach'; list:RedirectList} | {kind:'access'; list:RedirectList; rule:RedirectRule; revision:string; enabled:boolean}


export function RedirectPanel(props: Props) {
  const { t } = useLanguage()
  const [list, setList] = useState('')
  const [epoch, setEpoch] = useState(0)
  const [lists, setLists] = useState<Remote<RedirectList[]>>()
  const [rules, setRules] = useState<Remote<RedirectRule[]>>()
  const [items, setItems] = useState<Remote<RedirectItems>>()
  const [cursors, setCursors] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [form, setForm] = useState<'create' | 'add' | 'describe'>()
  const [confirm, setConfirm] = useState<Confirm>()
  const [edit,setEdit] = useState<RedirectItem>()
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [op, setOp] = useState<{id:string; status:string; attempt:number; verification?:EditVerification}>()
  const profileId = 'profileId' in props ? props.profileId : undefined
  const key = `${profileId}:${epoch}`
  const demo = 'demo' in props ? props.demo : undefined
  const canWrite = 'demo' in props || props.writes
  const listState = demo ? {key, data:demo.lists} : lists?.key === key ? lists : undefined
  const ruleState = demo ? {key, data:demo.rules} : rules?.key === key ? rules : undefined
  const listRows = listState && 'data' in listState ? listState.data : []
  const selected = listRows.find(item => item.id === list) ?? listRows[0]
  const listId = selected?.id
  const cursor = cursors[cursors.length - 1]
  const itemsKey = `${key}:${listId}:${cursor ?? ''}`
  const itemsState: Remote<RedirectItems> | undefined = demo && listId ? {key:itemsKey, data:{items:demo.entries[listId] ?? [], cursor:null}}
    : items?.key === itemsKey ? items : undefined
  const data = itemsState && 'data' in itemsState ? itemsState.data : undefined
  const appliedRules = ruleState && 'data' in ruleState ? ruleState.data.filter(rule => rule.list === selected?.name) : []
  const awaiting = op?.status === 'pending' || op?.status === 'running'

  useEffect(() => {
    if (!profileId) return
    let active = true
    void redirectsApi.lists(profileId).then(
      data => { if (active) setLists({key, data}) },
      problem => { if (active) setLists({key, error:errorText(problem)}) },
    )
    void redirectsApi.rules(profileId).then(
      data => { if (active) setRules({key, data}) },
      problem => { if (active) setRules({key, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [key, profileId])

  useEffect(() => {
    if (!profileId || !listId) return
    let active = true
    void redirectsApi.items(profileId, listId, cursor).then(
      data => { if (active) setItems({key:itemsKey, data}) },
      problem => { if (active) setItems({key:itemsKey, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [cursor, itemsKey, listId, profileId])

  useEffect(() => {
    if (!profileId || !op || !awaiting || op.attempt >= 12) return
    let active = true
    const timer = window.setTimeout(() => {
      void redirectsApi.status(profileId, op.id, op.verification).then(data => {
        if (!active) return
        setOp({...op, status:data.status, attempt:op.attempt + 1})
        if (data.status === 'completed') {
          setCursors([]); setEpoch(epoch => epoch + 1)
          if (op.verification) setNotice('Cloudflare confirmed the redirect edit.')
        }
      }).catch(problem => {
        if (active) {
          setError(errorText(problem))
          setOp({...op,status:'unknown',attempt:12})
          if (op.verification) { setCursors([]); setEpoch(epoch=>epoch+1) }
        }
      })
    }, 1500)
    return () => { active = false; window.clearTimeout(timer) }
  }, [awaiting, op, profileId])

  async function reviewEdit(item:RedirectItem,redirect:Redirect,comment:string) {
    if (!selected||busy||awaiting) return
    setBusy(true);setError('');setNotice('')
    try {
      if (demo) setConfirm({kind:'edit',list:selected,item,next:redirect,comment,revision:'sample',count:demo.entries[selected.id]?.length??0})
      else if (profileId) {
        const result=await redirectsApi.change(profileId,{operation:'previewEdit',list:selected.id,item:item.id,
          previous:item.redirect,previousComment:item.comment??null,redirect,comment})
        if (result.state==='editPreview') setConfirm({kind:'edit',list:selected,item,next:redirect,comment,...result.result})
      }
    } catch (problem) {setError(errorText(problem))}
    finally {setBusy(false)}
  }

  async function perform(change: Change) {
    setBusy(true); setNotice(''); setError('')
    try {
      if ('demo' in props) {
        const next = changeRedirectDemo(props.demo, change)
        props.onDemoChange(next)
        if (change.operation === 'createList') setList(next.lists[next.lists.length - 1]?.id ?? '')
        setNotice(change.operation === 'attachRule' || (change.operation === 'ruleAccess' || change.operation === 'detachRule') ? 'Demo redirect rule updated.' : 'Demo redirect list updated.')
      } else {
        const result = await redirectsApi.change(props.profileId, change)
        if (result.state === 'queued') setOp({id:result.result, status:'pending', attempt:0})
        else if (result.state==='editQueued') setOp({id:result.result.operation,status:'pending',attempt:0,verification:result.result.verification})
        else {
          if (result.state === 'created') setList(result.result.id)
          if (result.state === 'deleted') setList('')
          setCursors([]); setEpoch(value => value + 1); setNotice(result.state === 'rulesUpdated' ? 'Redirect rule settings updated.' : 'Redirect list updated.')
        }
      }
      setForm(undefined); setConfirm(undefined);setEdit(undefined)
    } catch (problem) {
      setError(errorText(problem))
      if (change.operation==='commitEdit') {setConfirm(undefined);setEdit(undefined);setCursors([]);setEpoch(value=>value+1)}
      if (change.operation === 'attachRule' || change.operation === 'ruleAccess') {
        setConfirm(undefined); setEpoch(value => value + 1)
      }
    }
    finally { setBusy(false) }
  }

  return <section className="panel">
    <div className="panel-head"><h2>{t('Bulk Redirects')}</h2>
      {demo ? <span className="eyebrow">{t('SYNTHETIC')}</span> : <Button disabled={busy} onClick={() => { setConfirm(undefined); setForm(undefined); setEdit(undefined); setCursors([]); setEpoch(value => value + 1) }}>{t('Refresh')}</Button>}</div>
    <p className="muted">{t('Lists only redirect traffic when an enabled account rule references them.')}</p>
    {!listState && <p aria-busy="true" className="muted">{t('Loading redirect lists…')}</p>}
    {listState && 'error' in listState && <p className="notice" role="alert">{t(listState.error)}</p>}
    {notice && <p role="status">{t(notice)}</p>}
    {error && <p className="notice" role="alert">{t(error)}</p>}
    {op && <div className="record">
      <span className="record-name"><strong>{t(op.status === 'completed' ? 'List change completed.' : op.status === 'failed' ? 'List change failed.' : 'Redirect operation status')}</strong><small>{op.id} · {t(op.status)}</small></span>
      {awaiting && op.attempt >= 12 && <Button onClick={() => setOp({...op, attempt:0})}>{t('Check status again')}</Button>}
    </div>}
    <div className="actions">
      {selected && <label className="inline-label">{t('Redirect list')}<select value={selected.id} disabled={busy} onChange={event => {
        setList(event.target.value); setCursors([]); setForm(undefined); setConfirm(undefined);setEdit(undefined)
      }}>{listRows.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label>}
      {canWrite && <Button disabled={busy || awaiting} onClick={() => {setForm('create'); setConfirm(undefined);setEdit(undefined)}}>{t('Create list')}</Button>}
      {selected && canWrite && <>
        <Button disabled={busy || awaiting} onClick={()=>{setForm('describe');setConfirm(undefined);setEdit(undefined)}}>{t('Edit list description')}</Button>
        <Button disabled={busy || awaiting} onClick={() => {setForm('add'); setConfirm(undefined);setEdit(undefined)}}>{t('Add redirect')}</Button>
        {selected.numItems === 0 && selected.numReferencingFilters === 0 &&
          <Button variant="danger" disabled={busy || awaiting} onClick={() => {setConfirm({kind:'delete', list:selected}); setForm(undefined)}}>{t('Delete empty list')}</Button>}
      </>}
    </div>
    {listState && 'data' in listState && !selected && <p className="muted">{t('No redirect lists returned.')}</p>}
    {selected && <>
      {selected.description && <p className="muted">{selected.description}</p>}
      <small>{t('{count} references reported by Cloudflare',{count:selected.numReferencingFilters})}</small>
      {ruleState && 'error' in ruleState && <p className="muted">{t('Rule bindings unavailable.')} {t(ruleState.error)}</p>}
      {ruleState && 'data' in ruleState && appliedRules.map(rule => <div key={rule.id} className="record">
        <span className="record-name">{rule.description || rule.id}</span><span className="tag">{t(rule.enabled == null ? 'Unknown' : rule.enabled ? 'Enabled' : 'Disabled')}</span>
        {canWrite && rule.editable && rule.revision && rule.enabled != null
          ? <Button disabled={busy || awaiting} onClick={() => {
            if (!rule.revision) return
            setForm(undefined); setConfirm({kind:'access', list:selected, rule, revision:rule.revision, enabled:!rule.enabled})
          }}>{t(rule.enabled ? 'Pause rule' : 'Enable rule')}</Button>
          : !rule.editable && <span className="muted">{t('Manage in Cloudflare')}</span>}
        {canWrite && rule.editable && rule.revision && <Button variant="danger" disabled={busy || awaiting} onClick={()=>{
          if (!rule.revision) return
          setForm(undefined);setConfirm({kind:'detach',list:selected,rule,revision:rule.revision})
        }}>{t('Detach account rule')}</Button>}
      </div>)}
      {ruleState && 'data' in ruleState && !appliedRules.length && <div className="actions">
        <p className="muted">{t('No account rule references this list.')}</p>
        {canWrite && <Button disabled={busy || awaiting} onClick={() => {setForm(undefined); setConfirm({kind:'attach', list:selected})}}>{t('Bind and enable rule')}</Button>}
      </div>}
      {itemsState && 'error' in itemsState && <p role="alert" className="notice">{t(itemsState.error)}</p>}
      {!itemsState && <p className="muted" aria-busy="true">{t('Loading redirects…')}</p>}
      {data?.items.map(item => <div className="record dns-row" key={item.id}>
        <span className="tag">{item.redirect.status_code}</span>
        <span className="record-name"><strong>{item.redirect.source_url}</strong><small>{item.redirect.target_url}</small></span>
        {canWrite && <div className="actions">
          {selected.numItems<=500 && <Button disabled={busy||awaiting} onClick={()=>{setForm(undefined);setConfirm(undefined);setEdit(item);setError('')}}>{t('Edit redirect')}</Button>}
          <Button variant="danger" disabled={busy || awaiting} onClick={() => {setConfirm({kind:'remove', item, list:selected}); setForm(undefined);setEdit(undefined)}}>{t('Delete')}</Button>
        </div>}
      </div>)}
      {data && (cursors.length > 0 || data.cursor) && <div className="actions list-pages">
        <Button disabled={!cursors.length} onClick={() => setCursors(history => history.slice(0,-1))}>{t('Previous')}</Button>
        <span>{t('Page {page}', {page:cursors.length + 1})}</span>
        <Button disabled={!data.cursor || cursors.includes(data.cursor)} onClick={() => { if (data.cursor) setCursors([...cursors,data.cursor]) }}>{t('Next')}</Button>
      </div>}
    </>}
    {confirm && selected?.id === confirm.list.id && <div className="notice">
      {confirm.kind === 'edit' ? <div className="stack">
        <p>{t('Review the change. Cloudflare replaces the entire list of {count} entries when saving.',{count:confirm.count})}</p>
        <RedirectPreview label={t('Current redirect')} redirect={confirm.item.redirect} comment={confirm.item.comment}/>
        <RedirectPreview label={t('Proposed redirect')} redirect={confirm.next} comment={confirm.comment}/>
        <Button variant="default" disabled={busy||awaiting} onClick={()=>void perform({
          operation:'commitEdit',list:confirm.list.id,item:confirm.item.id,revision:confirm.revision,redirect:confirm.next,comment:confirm.comment,
        })}>{t('Confirm redirect edit')}</Button>
      </div> : confirm.kind === 'attach' || confirm.kind === 'access' ? <>
        <span>{t(confirm.kind === 'attach' ? 'Add and enable an account rule for {name}? It will run after existing rules.' : confirm.enabled ? 'Enable the account rule for {name}?' : 'Pause the account rule for {name}?', {name:confirm.list.name})}</span>
        <Button variant="default" disabled={busy || awaiting} onClick={() => void perform(confirm.kind === 'attach'
          ? {operation:'attachRule', list:confirm.list.id}
          : {operation:'ruleAccess', list:confirm.list.id, id:confirm.rule.id, revision:confirm.revision, enabled:confirm.enabled})}>{t('Confirm')}</Button>
      </> : confirm.kind === 'detach' ? <>
        <span>{t('Detach the CFDeck rule for {name}? The list and its entries will remain.',{name:confirm.list.name})}</span>
        <Button variant="danger" disabled={busy || awaiting} onClick={()=>void perform({operation:'detachRule',list:confirm.list.id,id:confirm.rule.id,revision:confirm.revision})}>{t('Confirm')}</Button>
      </> : <>
        <span>{t('Confirm deletion of {name}.', {name:confirm.kind === 'delete' ? confirm.list.name : confirm.item.redirect.source_url})}</span>
        <Button variant="danger" disabled={busy || awaiting} onClick={() => void perform(confirm.kind === 'delete'
          ? {operation:'deleteList', list:confirm.list.id, name:confirm.list.name}
          : {operation:'remove', list:confirm.list.id, item:confirm.item.id})}>{t('Confirm deletion')}</Button>
      </>}
      <Button disabled={busy} onClick={() => setConfirm(undefined)}>{t('Cancel')}</Button>
    </div>}
    {form === 'create' && <form className="settings-form" onSubmit={event => {
      event.preventDefault()
      const values = new FormData(event.currentTarget)
      void perform({operation:'createList', name:String(values.get('name') ?? '').trim(), description:String(values.get('description') ?? '').trim()})
    }}>
      <label>{t('List name')}<input name="name" required maxLength={50} pattern="[a-zA-Z0-9_]+"/></label>
      <label>{t('Description')}<input name="description" maxLength={500}/></label>
      <div className="actions"><Button type="submit" variant="default" disabled={busy || awaiting}>{t('Create list')}</Button><Button type="button" onClick={() => setForm(undefined)}>{t('Cancel')}</Button></div>
    </form>}
    {form === 'describe' && selected && <form className="settings-form" onSubmit={event=>{
      event.preventDefault()
      const description=String(new FormData(event.currentTarget).get('description')).trim()
      void perform({operation:'describe',list:selected.id,expected:selected.description ?? null,description})
    }}>
      <label>{t('Description')}<input name="description" defaultValue={selected.description ?? ''} maxLength={500}/></label>
      <div className="actions"><Button type="submit" disabled={busy || awaiting}>{t('Save description')}</Button><Button type="button" onClick={()=>setForm(undefined)}>{t('Cancel')}</Button></div>
    </form>}
    {selected && (form==='add'||edit) && <div hidden={confirm?.kind==='edit'}><RedirectForm key={edit?.id??selected.id} item={edit}
      disabled={busy||awaiting} onCancel={()=>{setForm(undefined);setEdit(undefined)}} onSubmit={(redirect,comment)=>{
        if(edit) void reviewEdit(edit,redirect,comment)
        else void perform({operation:'add',list:selected.id,redirect,comment})
      }}/></div>}
  </section>
}

function RedirectPreview({label,redirect,comment}: {label:string;redirect:Redirect;comment?:string|null}) {
  const {t}=useLanguage()
  const flags=[
    redirect.include_subdomains&&t('Include subdomains'), redirect.subpath_matching&&t('Match subpaths'),
    redirect.preserve_path_suffix&&t('Preserve path suffix'), redirect.preserve_query_string&&t('Preserve query string'),
  ].filter(Boolean)
  return <div className="record-name">
    <small>{label}</small><strong>{redirect.status_code} · {redirect.source_url}</strong>
    <small>{redirect.target_url}</small><small>{flags.join(' · ')||t('No redirect options enabled.')}</small>
    {comment&&<small>{t('Comment')}: {comment}</small>}
  </div>
}

function RedirectForm({item,disabled,onSubmit,onCancel}: {item?:RedirectItem;disabled:boolean;onSubmit:(redirect:Redirect,comment:string)=>void;onCancel:()=>void}) {
  const {t}=useLanguage()
  const row=item?.redirect
  return <form className="settings-form" onSubmit={event=>{
    event.preventDefault()
    const values=new FormData(event.currentTarget)
    onSubmit({
      source_url:String(values.get('source')??'').trim(),target_url:String(values.get('target')??'').trim(),
      status_code:Number(values.get('code')),include_subdomains:values.has('subdomains'),subpath_matching:values.has('subpaths'),
      preserve_path_suffix:values.has('suffix'),preserve_query_string:values.has('query'),
    },String(values.get('comment')??'').trim())
  }}>
    <label>{t('Source URL')}<input name="source" required maxLength={4096} defaultValue={row?.source_url} placeholder="old.example/docs"/></label>
    <label>{t('Destination URL')}<input name="target" type="url" required maxLength={4096} defaultValue={row?.target_url} placeholder="https://new.example/docs"/></label>
    <label>{t('HTTP status code')}<select name="code" defaultValue={row?.status_code??302}>{[301,302,307,308].map(code=><option key={code}>{code}</option>)}</select></label>
    <label>{t('Comment')}<input name="comment" maxLength={500} defaultValue={item?.comment??''}/></label>
    <label className="inline-label"><input name="subdomains" type="checkbox" defaultChecked={row?.include_subdomains}/>{t('Include subdomains')}</label>
    <label className="inline-label"><input name="subpaths" type="checkbox" defaultChecked={row?.subpath_matching}/>{t('Match subpaths')}</label>
    <label className="inline-label"><input name="suffix" type="checkbox" defaultChecked={row?.preserve_path_suffix??true}/>{t('Preserve path suffix')}</label>
    <label className="inline-label"><input name="query" type="checkbox" defaultChecked={row?.preserve_query_string}/>{t('Preserve query string')}</label>
    <div className="actions"><Button type="submit" variant="default" disabled={disabled}>{t(item?'Review redirect edit':'Add redirect')}</Button>
      <Button type="button" onClick={onCancel}>{t('Cancel')}</Button></div>
  </form>
}
