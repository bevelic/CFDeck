import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { Pagination } from '../../components/Pagination'
import { errorText } from '../../model/live'
import { useProviderQuery } from '../../model/useProviderQuery'
import { trustApi, type Condition, type Conditions, type PolicyChange, type PolicyPosition, type PolicyRules } from '../../model/zeroTrust'

const sections = {include:'Include',require:'Require',exclude:'Exclude'} as const
const selectorNames:Record<string,string>={email:'Email address',email_domain:'Email domain',ip:'Network CIDR',geo:'Country code',group:'Access group ID',
  login_method:'Identity provider ID',ip_list:'IP list ID',email_list:'Email list ID',service_token:'Service token ID',device_posture:'Device posture ID',
  everyone:'Everyone',any_valid_service_token:'Any valid service token'}
const kinds=Object.keys(sections) as (keyof typeof sections)[]
const choices=['allow','deny','non_identity','bypass']

export function ReusableAccessPolicies({id,canWrite}: {id:string;canWrite:boolean}) {
  const {t}=useLanguage()
  const [open,setOpen]=useState(false)
  const [page,setPage]=useState(1)
  const [selected,setSelected]=useState<string>()
  const [creating,setCreating]=useState(false)
  const [notice,setNotice]=useState('')
  const load=useCallback(()=>trustApi.reusablePolicies(id,page),[id,page])
  const {data,refresh}=useProviderQuery(open?load:undefined)
  function changed(change:PolicyChange) {
    setCreating(false);setSelected(undefined);setNotice('Cloudflare confirmed the Access policy change.')
    if (change.operation==='remove' && data && typeof data!=='string' && data.items.length===1 && page>1) setPage(page-1)
    else refresh()
  }
  return <details className="panel stack" onToggle={event=>{const next=event.currentTarget.open;setOpen(next);if(!next) {setCreating(false);setSelected(undefined);setNotice('')}}}>
    <summary>{t('Reusable Access policies')}</summary>
    {open && <div className="stack">
      <p className="muted">{t('An account policy can be shared by multiple applications. Editing it affects all applications that use it.')}</p>
      {notice && <p role="status">{t(notice)}</p>}
      {canWrite && !creating && <div><Button onClick={()=>{setCreating(true);setSelected(undefined);setNotice('')}}>{t('Create reusable policy')}</Button></div>}
      {creating && <PolicyEditor saveChange={change=>trustApi.changeReusablePolicy(id,change)} onClose={()=>setCreating(false)} onChanged={changed}/>}
      {typeof data==='string' ? <p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p> : !data ? <p aria-busy="true">{t('Loading Access policies…')}</p> : <>
        {!data.items.length && <p>{t('No Access policies returned.')}</p>}
        {data.items.map(row=><div className="stack" key={row.id}>
          <div className="record"><span className="record-name"><strong>{row.name}</strong><small>{t('Applications using this policy: {count}',{count:row.appCount ?? t('Unknown')})}</small></span>
            <span className="tag">{t(row.decision)}</span>
            <Button aria-expanded={selected===row.id} disabled={creating} onClick={()=>{setNotice('');setSelected(value=>value===row.id?undefined:row.id)}}>{t('Policy details')}</Button>
          </div>
          {selected===row.id && <ReusableDetail id={id} policy={row.id} canWrite={canWrite} onChanged={changed}/>}
        </div>)}
        <Pagination page={page} total={data.totalPages} count={data.items.length} onPage={value=>{setSelected(undefined);setCreating(false);setPage(value)}}/>
      </>}
    </div>}
  </details>
}

function ReusableDetail({id,policy,canWrite,onChanged}: {id:string;policy:string;canWrite:boolean;onChanged:(change:PolicyChange)=>void}) {
  const {t}=useLanguage()
  const load=useCallback(()=>trustApi.reusablePolicy(id,policy),[id,policy])
  const {data,refresh}=useProviderQuery(load)
  const [view,setView]=useState<'edit'|'remove'>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  if (!data) return <p aria-busy="true">{t('Loading policy conditions…')}</p>
  if (typeof data==='string') return <p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p>
  const snapshot=data
  async function remove() {
    if (!canWrite || busy || view!=='remove' || snapshot.policy.appCount!==0) return
    setBusy(true);setError('')
    const change={operation:'remove' as const,policy,fingerprint:snapshot.fingerprint}
    try {await trustApi.changeReusablePolicy(id,change);onChanged(change)}
    catch (problem) {setError(errorText(problem));setView(undefined);refresh()}
    finally {setBusy(false)}
  }
  return <div className="stack">
    <PolicyConditionsSummary conditions={snapshot.conditions}/>
    {error && <p role="alert">{t(error)}</p>}
    {canWrite && !view && <div className="actions"><Button onClick={()=>setView('edit')}>{t('Edit reusable policy')}</Button>
      {snapshot.policy.appCount===0 && <Button variant="danger" onClick={()=>setView('remove')}>{t('Delete reusable policy')}</Button>}
    </div>}
    {canWrite && view==='edit' && <PolicyEditor saveChange={change=>trustApi.changeReusablePolicy(id,change)} snapshot={snapshot} onChanged={onChanged} onClose={()=>setView(undefined)}/>}
    {canWrite && view==='remove' && <div className="notice stack">
      <p>{t('Permanently delete the unused policy {name}?',{name:snapshot.policy.name})}</p>
      <div className="actions"><Button variant="danger" disabled={busy} onClick={()=>void remove()}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>setView(undefined)}>{t('Cancel')}</Button></div>
    </div>}
  </div>
}

export function PolicyConditionsSummary({conditions}: {conditions:PolicyRules}) {
  const {t}=useLanguage()
  return <dl className="notice stack">
    {kinds.map(kind=><div key={kind}>
      <dt>{t(sections[kind])}</dt>
      <dd>{conditions[kind]===null?t('Unknown'):conditions[kind]?.map(rule=>[t(selectorNames[rule.kind]??rule.kind),...rule.values].join(': ')).join(' · ')||t('None specified')}</dd>
    </div>)}
  </dl>
}

type EditorSnapshot={fingerprint:string;policy:{id:string;name:string;decision:string;precedence?:number};conditions:PolicyRules}
type EditorChange=Exclude<PolicyChange,{operation:'remove'}>

function initialConditions(snapshot?:EditorSnapshot):Conditions {
  function translate(group:keyof PolicyRules):Condition[] {
    return (snapshot?.conditions[group]??[]).flatMap(rule=>selectorNames[rule.kind]&&(
      rule.values.length===1 || ['everyone','any_valid_service_token'].includes(rule.kind)) ? [{kind:rule.kind,value:rule.values[0]??''}]:[])
  }
  return {include:snapshot?translate('include'):[{kind:'email',value:''}],require:translate('require'),exclude:translate('exclude')}
}

export function PolicyEditor({saveChange,snapshot,onChanged,onClose,scopedOrder}: {
  saveChange:(change:EditorChange,precedence?:number)=>Promise<void>
  snapshot?:EditorSnapshot;onChanged:(change:EditorChange)=>void;onClose:()=>void;scopedOrder?:PolicyPosition[]
}) {
  const {t}=useLanguage()
  const [replace,setReplace]=useState(!snapshot)
  const [conditions,setConditions]=useState(()=>initialConditions(snapshot))
  const [pending,setPending]=useState<{change:EditorChange;precedence?:number}>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [omitted]=useState(()=>{const initial=initialConditions(snapshot);return !!snapshot && kinds.some(kind=>(snapshot.conditions[kind]?.length??0)!==initial[kind].length)})
  function edit(kind:keyof Conditions,index:number,update:Partial<Condition>) {
    setConditions(value=>({...value,[kind]:value[kind].map((row,i)=>index===i?{...row,...update}:row)}))
  }
  async function save() {
    if (!pending || busy) return
    setBusy(true);setError('')
    try {await saveChange(pending.change,pending.precedence);onChanged(pending.change)}
    catch (problem) {setError(errorText(problem));setPending(undefined)}
    finally {setBusy(false)}
  }
  return <div className="stack">
    {error && <p role="alert">{t(error)}</p>}
    <form className="notice stack" onSubmit={event=>{
      event.preventDefault()
      const form=new FormData(event.currentTarget),name=String(form.get('name')).trim(),decision=String(form.get('decision'))
      if (!name || (replace && !conditions.include.length)) return
      const precedence=scopedOrder ? Number(form.get('precedence')) : undefined
      if (precedence!==undefined && (!Number.isInteger(precedence)||precedence<1||precedence>2147483647||
        scopedOrder?.some(row=>row.id!==snapshot?.policy.id&&row.precedence===precedence))) {
        setError('Use a positive precedence number not used by another policy in this app.');return
      }
      setError('');setPending({precedence,change:snapshot?{operation:'edit',policy:snapshot.policy.id,fingerprint:snapshot.fingerprint,name,decision,conditions:replace?conditions:null}
        :{operation:'create',name,decision,conditions}})
    }}>
      <fieldset disabled={!!pending || busy} className="stack">
        <legend>{t(scopedOrder ? snapshot?'Edit app policy':'Create app policy' : snapshot?'Edit reusable policy':'Create reusable policy')}</legend>
        <div className="actions"><label>{t('Policy name')}<input name="name" defaultValue={snapshot?.policy.name} required maxLength={256}/></label>
          <label>{t('Policy decision')}<select name="decision" defaultValue={snapshot?.policy.decision??'allow'}>
            {choices.map(value=><option key={value} value={value}>{t(value)}</option>)}
          </select></label></div>
        {scopedOrder && <>
          <label>{t('Policy precedence')}<input name="precedence" type="number" min={1} max={2147483647} step={1} required defaultValue={snapshot?.policy.precedence}/></label>
          <p>{t('Choose an unused precedence. Cloudflare evaluates Bypass and Service Auth before Allow and Block.')}</p>
          {scopedOrder.length>0 && <ul>{scopedOrder.map(row=><li className="record-name" key={row.id}>{row.precedence} · {row.name}</li>)}</ul>}
        </>}
        {snapshot && <label className="inline-label"><input type="checkbox" checked={replace} onChange={event=>setReplace(event.target.checked)}/>{t('Replace the policy conditions')}</label>}
        {replace && <>
          {omitted && <p>{t('Review all conditions before saving. Replacing removes any existing selectors not listed below.')}</p>}
          {kinds.map(kind=><div key={kind} className="stack"><h4>{t(sections[kind])}</h4>
            {conditions[kind].map((row,index)=><div key={index} className="actions">
              <label>{t('Condition type')}<select value={row.kind} onChange={event=>edit(kind,index,{kind:event.target.value,value:''})}>
                {Object.entries(selectorNames).map(([kind,label])=><option key={kind} value={kind}>{t(label)}</option>)}
              </select></label>
              {!['everyone','any_valid_service_token'].includes(row.kind) && <label>{t('Condition value')}<input required value={row.value} maxLength={253}
                onChange={event=>edit(kind,index,{value:event.target.value})}/></label>}
              <Button onClick={()=>setConditions(value=>({...value,[kind]:value[kind].filter((_,i)=>i!==index)}))}>{t('Remove condition')}</Button>
            </div>)}
            <div><Button onClick={()=>setConditions(value=>({...value,[kind]:[...value[kind],{kind:'email',value:''}]}))}>{t('Add condition')}</Button></div>
          </div>)}
        </>}
        <div className="actions"><Button type="submit" disabled={replace&&!conditions.include.length}>{t('Review policy change')}</Button>
          <Button onClick={onClose}>{t('Cancel')}</Button></div>
      </fieldset>
    </form>
    {pending && <div className="notice stack">
      <p>{t('Save {name} with decision {decision}? Changes to a linked policy can grant or block access immediately.',
        {name:pending.change.name,decision:t(pending.change.decision)})}</p>
      {pending.precedence!==undefined && <p>{t('Precedence: {order}',{order:pending.precedence})}</p>}
      {replace && snapshot && <p>{t('The Include, Require and Exclude lists will be replaced with those shown in the form.')}</p>}
      <div className="actions"><Button disabled={busy} onClick={()=>void save()}>{t('Confirm')}</Button>
        <Button disabled={busy} onClick={()=>setPending(undefined)}>{t('Cancel')}</Button></div>
    </div>}
  </div>
}
