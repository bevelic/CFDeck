import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { useProviderQuery } from '../../model/useProviderQuery'
import { trustApi } from '../../model/zeroTrust'
import { PolicyEditor } from './ReusableAccessPolicies'

export function ScopedAccessPolicy({id,app,policy,canWrite,onClose,onChanged}: {
  id:string;app:string;policy:string|null;canWrite:boolean;onClose:()=>void;onChanged:()=>void
}) {
  const {t}=useLanguage()
  const load=useCallback(()=>trustApi.scopedPolicy(id,app,policy),[id,app,policy])
  const {data,refresh}=useProviderQuery(canWrite?load:undefined)
  const [remove,setRemove]=useState(false)
  const [confirmation,setConfirmation]=useState('')
  const [busy,setBusy]=useState(false)
  const [notice,setNotice]=useState('')
  if (!canWrite) return null
  if (typeof data==='string') return <div className="notice stack"><p role="alert">{t(data)}</p>
    <div className="actions"><Button onClick={refresh}>{t('Retry')}</Button><Button onClick={onClose}>{t('Close')}</Button></div>
  </div>
  if (!data) return <p aria-busy="true">{t('Loading Access policies…')} <Button onClick={onClose}>{t('Cancel')}</Button></p>
  const snapshot=data.current ? {...data.current,fingerprint:data.fingerprint} : undefined
  async function deletePolicy() {
    if (!canWrite||!policy||!snapshot||!remove||busy||confirmation.trim()!==snapshot.policy.name) return
    setBusy(true);setNotice('')
    try {
      await trustApi.changeScopedPolicy(id,app,{operation:'remove',policy,fingerprint:snapshot.fingerprint,confirmedName:confirmation})
      onChanged()
    } catch (problem) {setNotice(errorText(problem));setRemove(false);setConfirmation('');refresh()}
    finally {setBusy(false)}
  }
  return <div className="stack">
    <p>{t('These changes apply only to {name}.',{name:data.appName})}</p>
    {notice && <p role="alert">{t(notice)}</p>}
    {!remove && (snapshot?.editable!==false ? <PolicyEditor snapshot={snapshot} scopedOrder={data.order} onClose={onClose} onChanged={onChanged}
      saveChange={async(change,precedence)=>{
        if (precedence===undefined||!canWrite) throw Error('This credential is read only in CFDeck.')
        await trustApi.changeScopedPolicy(id,app,{...change,precedence,fingerprint:data.fingerprint})
      }}/> : <div className="actions"><p>{t('This Access policy has settings CFDeck cannot safely update.')}</p><Button onClick={onClose}>{t('Close')}</Button></div>)}
    {snapshot && !remove && <div><Button variant="danger" onClick={()=>setRemove(true)}>{t('Delete app policy')}</Button></div>}
    {snapshot && remove && <form className="notice stack" onSubmit={event=>{event.preventDefault();void deletePolicy()}}>
      <p>{t('Delete {policy} from {app}? Existing users can gain or lose access.',{policy:snapshot.policy.name,app:data.appName})}</p>
      <label>{t('Type {name} to confirm',{name:snapshot.policy.name})}
        <input maxLength={256} autoComplete="off" value={confirmation} disabled={busy} onChange={event=>setConfirmation(event.target.value)}/>
      </label>
      <div className="actions">
        <Button type="submit" variant="danger" disabled={busy||confirmation.trim()!==snapshot.policy.name}>{t('Confirm policy deletion')}</Button>
        <Button disabled={busy} onClick={()=>{setRemove(false);setConfirmation('')}}>{t('Cancel')}</Button>
      </div>
    </form>}
  </div>
}
