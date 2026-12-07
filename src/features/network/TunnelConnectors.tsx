import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { useProviderQuery } from '../../model/useProviderQuery'
import { trustApi, type Connector, type Tunnel } from '../../model/zeroTrust'

export function ConnectorDetails({id,tunnel,connector,canWrite,onChanged}: {id:string;tunnel:string;connector:string;canWrite:boolean;onChanged:()=>void}) {
  const {t}=useLanguage()
  const [open,setOpen]=useState(false)
  const [confirm,setConfirm]=useState(false)
  const [busy,setBusy]=useState(false)
  const [message,setMessage]=useState('')
  const load=useCallback(()=>trustApi.connector(id,tunnel,connector),[id,tunnel,connector])
  const query=useProviderQuery(open?load:undefined)
  const row=query.data
  async function disconnect(value: Connector) {
    if (busy || !canWrite || !confirm) return
    setBusy(true);setMessage('')
    try {await trustApi.disconnect(id,tunnel,connector,value.runAt);onChanged()}
    catch (problem) {setMessage(errorText(problem));query.refresh()}
    finally {setBusy(false);setConfirm(false)}
  }
  return <details className="stack" onToggle={event=>{setOpen(event.currentTarget.open);setConfirm(false);setMessage('')}}>
    <summary>{t('Connector details')}</summary>
    {open && <div className="stack">
      {message && <p role="alert">{t(message)}</p>}
      {!row ? <p aria-busy="true">{t('Loading connector details…')}</p> : typeof row==='string'
        ? <p role="alert">{t(row)} <Button disabled={busy} onClick={query.refresh}>{t('Retry')}</Button></p>
        : <>
          <p>{t('Architecture')}: {row.arch || t('Unknown')} · {t('Configuration version')}: {row.configVersion ?? t('Unknown')}</p>
          {!!row.connections?.length && <ul>{row.connections.map((connection,index)=><li key={connection.id??index}>
            {connection.coloName ?? t('Unknown')}{connection.openedAt && ` · ${connection.openedAt}`}
          </li>)}</ul>}
          {canWrite&&!confirm && <div><Button variant="danger" onClick={()=>setConfirm(true)}>{t('Review connector disconnect')}</Button></div>}
          {canWrite&&confirm && <div className="notice stack">
            <p>{t('Disconnect only this connector? Traffic may be interrupted. If the process is still running with valid credentials, it may reconnect.')}</p>
            <div className="actions"><Button variant="danger" disabled={busy} onClick={()=>void disconnect(row)}>{t('Disconnect connector')}</Button>
              <Button disabled={busy} onClick={()=>setConfirm(false)}>{t('Cancel')}</Button></div>
          </div>}
        </>}
    </div>}
  </details>
}

export function TunnelDeployment({id,tunnel}: {id:string;tunnel:Tunnel}) {
  const {t}=useLanguage()
  const [open,setOpen]=useState(false)
  return <details className="stack" onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t('Deployment token')}</summary>
    {open && <DeploymentControls key={`${id}:${tunnel.id}`} id={id} tunnel={tunnel}/>}
  </details>
}

function DeploymentControls({id,tunnel}: {id:string;tunnel:Tunnel}) {
  const {t}=useLanguage()
  const [token,setToken]=useState('')
  const [visible,setVisible]=useState(false)
  const [confirmation,setConfirmation]=useState<string>()
  const [busy,setBusy]=useState(false)
  const [message,setMessage]=useState('')
  const [error,setError]=useState('')
  const [needsRead,setNeedsRead]=useState(false)
  async function retrieve(rotate:boolean) {
    if (busy || (rotate && (confirmation!==tunnel.name || needsRead))) return
    setToken('');setVisible(false);setBusy(true);setMessage('');setError('');setConfirmation(undefined)
    try {
      setToken(await (rotate?trustApi.rotateToken(id,tunnel.id,tunnel.name):trustApi.deploymentToken(id,tunnel.id)))
      setNeedsRead(false)
      setMessage(rotate?'Cloudflare confirmed the replacement token. Update your cloudflared replicas.':'Deployment token retrieved.')
    } catch (problem) {
      setError(errorText(problem));if (rotate) setNeedsRead(true)
    } finally {setBusy(false)}
  }
  async function copy() {
    if (!token) return
    try {await navigator.clipboard.writeText(token);setMessage('Copied to clipboard');setError('')}
    catch {setVisible(true);setError('Clipboard is unavailable in this window')}
  }
  return <div className="stack">
    <p className="muted">{t('Anyone with this token can run this tunnel. CFDeck only keeps it on this screen until you clear it or leave.')}</p>
    {error && <p role="alert">{t(error)}</p>}{message && <p role="status">{t(message)}</p>}
    <div className="actions">
      <Button disabled={busy} onClick={()=>void retrieve(false)}>{t('Retrieve current token')}</Button>
      <Button variant="danger" disabled={busy || needsRead || confirmation!==undefined} onClick={()=>{setToken('');setVisible(false);setConfirmation('');setMessage('');setError('')}}>{t('Review token rotation')}</Button>
      {token && <>
        <Button disabled={busy} onClick={()=>void copy()}>{t('Copy deployment token')}</Button>
        <Button onClick={()=>setVisible(value=>!value)} aria-expanded={visible}>{t(visible?'Hide token':'Show token')}</Button>
        <Button onClick={()=>{setToken('');setVisible(false);setMessage('');setError('')}}>{t('Clear token from screen')}</Button>
      </>}
    </div>
    {visible && token && <label>{t('Deployment token')}<input readOnly autoComplete="off" spellCheck={false} value={token} onFocus={event=>event.currentTarget.select()}/></label>}
    {confirmation!==undefined && <form className="notice stack" onSubmit={event=>{event.preventDefault();void retrieve(true)}}>
      <p>{t('After rotation the old token cannot open connections. Existing replicas can stay connected. Update replicas with the new token before disconnecting them.')}</p>
      <label>{t('Type {name} to rotate this tunnel token.',{name:tunnel.name})}
        <input value={confirmation} onChange={event=>setConfirmation(event.target.value)} autoComplete="off" spellCheck={false} required/>
      </label>
      <div className="actions"><Button variant="danger" type="submit" disabled={busy||confirmation!==tunnel.name}>{t('Rotate deployment token')}</Button>
        <Button onClick={()=>setConfirmation(undefined)}>{t('Cancel')}</Button></div>
    </form>}
  </div>
}
