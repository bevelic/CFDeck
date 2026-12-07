import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { storageApi, type R2CorsChange } from '../../model/storage'
import { useProviderQuery } from '../../model/useProviderQuery'

const example=JSON.stringify({rules:[{allowed:{origins:['http://localhost:5173'],methods:['GET','HEAD']},maxAgeSeconds:3600}]},null,2)

export function R2BucketCors({id,bucket,canWrite,onClose}: {
  id:string;bucket:string;canWrite:boolean;onClose:()=>void
}) {
  const {t}=useLanguage()
  const load=useCallback(()=>storageApi.cors(id,bucket),[id,bucket])
  const {data,refresh}=useProviderQuery(load)
  const [editor,setEditor]=useState<{text:string;fingerprint:string}>()
  const [plan,setPlan]=useState<{change:R2CorsChange;count:number;wildcard:boolean}>()
  const [feedback,setFeedback]=useState<{ok:boolean;text:string}>()
  const [saving,setSaving]=useState(false)
  const policy=typeof data==='object'?data:undefined

  function prepare() {
    if (!editor||!canWrite) return
    try {
      const doc:unknown=JSON.parse(editor.text)
      if (!doc||typeof doc!=='object'||!('rules' in doc)||!Array.isArray(doc.rules)||doc.rules.length<1||doc.rules.length>100) throw Error()
      setPlan({change:{operation:'replace',fingerprint:editor.fingerprint,policy:editor.text},count:doc.rules.length,
        wildcard:doc.rules.some(rule=>Array.isArray(rule?.allowed?.origins)&&rule.allowed.origins.some((origin:unknown)=>typeof origin==='string'&&origin.includes('*')))})
      setFeedback(undefined)
    } catch {setFeedback({ok:false,text:'Enter CORS JSON with 1 to 100 rules.'})}
  }

  async function apply() {
    if (!canWrite||!plan||saving) return
    setSaving(true);setFeedback(undefined)
    try {
      await storageApi.changeCors(id,bucket,plan.change)
      setFeedback({ok:true,text:'Cloudflare confirmed the CORS change.'})
      setEditor(undefined);refresh()
    } catch (problem) {
      setFeedback({ok:false,text:errorText(problem)})
      if (typeof problem==='object'&&problem!==null&&'kind' in problem&&problem.kind!=='validation') {
        setEditor(undefined);refresh()
      }
    } finally {setSaving(false);setPlan(undefined)}
  }

  return <section className="notice stack" aria-label={t('Bucket CORS')}>
    <div className="actions"><strong>{t('Bucket CORS')} · {bucket}</strong><Button disabled={saving} onClick={onClose}>{t('Close')}</Button></div>
    <p>{t('CORS controls which browser origins may read permitted responses. It does not grant access to private objects.')}</p>
    {feedback && <p role={feedback.ok?'status':'alert'}>{t(feedback.text)}</p>}
    {!data?<p aria-busy="true">{t('Loading bucket CORS…')}</p>:typeof data==='string'?<p role="alert">{t(data)} <Button onClick={refresh}>{t('Retry')}</Button></p>:null}
    {policy && !editor && !plan && <>
      {policy.rules.length?<pre className="r2-cors-json">{JSON.stringify({rules:policy.rules},null,2)}</pre>:<p>{t('No CORS policy is configured.')}</p>}
      {canWrite && <div className="actions">
        <Button onClick={()=>{setFeedback(undefined);setEditor({text:policy.rules.length?JSON.stringify({rules:policy.rules},null,2):example,fingerprint:policy.fingerprint})}}>{t('Edit CORS JSON')}</Button>
        {!!policy.rules.length && <Button variant="danger" onClick={()=>{setFeedback(undefined);setPlan({change:{operation:'clear',fingerprint:policy.fingerprint},count:0,wildcard:false})}}>{t('Remove all CORS rules')}</Button>}
      </div>}
    </>}
    {editor && !plan && <form className="stack r2-cors-editor" onSubmit={event=>{event.preventDefault();prepare()}}>
      <label>{t('CORS policy JSON')}
        <textarea className="r2-cors-json" value={editor.text} onChange={event=>setEditor({...editor,text:event.target.value})} maxLength={65536} spellCheck={false} autoCapitalize="none" rows={12}/>
      </label>
      <div className="actions"><Button type="submit">{t('Review CORS change')}</Button><Button onClick={()=>setEditor(undefined)}>{t('Cancel')}</Button></div>
    </form>}
    {plan && <div className="stack">
      <p>{t(plan.change.operation==='clear'?'Remove every CORS rule from {bucket}?':'Replace the CORS policy for {bucket} with {count} rules?',
        {bucket,count:plan.count})}</p>
      {plan.wildcard && <p>{t('A wildcard origin can allow browser requests from additional sites. Check whether narrower origins will work.')}</p>}
      {plan.change.operation==='replace' && <pre className="r2-cors-json">{plan.change.policy}</pre>}
      <div className="actions">
        <Button variant={plan.change.operation==='clear'?'danger':'default'} disabled={saving||!canWrite} onClick={()=>void apply()}>{t('Confirm CORS change')}</Button>
        <Button disabled={saving} onClick={()=>setPlan(undefined)}>{t('Cancel')}</Button>
      </div>
    </div>}
  </section>
}
