import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import { ArrowDownToLine, Folder, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { SwipeRow } from '../../components/SwipeRow'
import { dnsApi } from '../../model/dns'
import { errorText, type Profile } from '../../model/live'
import { useProviderQuery } from '../../model/useProviderQuery'
import { R2Domains } from './R2Domains'
import { isUnknownUpload, maxDownloadBytes, maxUploadBytes, partBytes, publicObjectUrl, sendParts, servingOrigin, storageApi, type IncomingFile, type ObjectEntry, type ObjectInfo, type ObjectPage, type ObjectRemoval, type ObjectVersion, type UploadPart, type UploadTarget, type UploadTicket } from '../../model/storage'

type Result = { key: string; data: ObjectPage } | { key: string; error: string }
type Multipart = { target: UploadTarget; ticket: UploadTicket; parts: UploadPart[] }
const R2Buckets=lazy(()=>import('./R2Buckets').then(module=>({default:module.R2Buckets})))
const removalLabel={removed:'Object deleted.',absent:'Already absent',changed:'Object changed',rejected:'R2 rejected the delete',unverified:'Could not verify'} as const
function version(object:ObjectEntry):ObjectVersion|undefined {
  if(object.etag&&/^(?:"[a-z0-9-]{1,128}"|[a-z0-9-]{1,128})$/i.test(object.etag)) return {key:object.key,etag:object.etag}
}

export function R2Browser({profile, onSettings, incomingFile, onIncomingConsumed}: {profile: Profile; onSettings: () => void; incomingFile?: IncomingFile; onIncomingConsumed: () => void}) {
  const { t, language } = useLanguage()
  const credential = profile.credentials.find(item => item.provider === 'r2')
  const [bucket, setBucket] = useState(credential?.bucket ?? '')
  const [selection, setSelection] = useState('')
  const [prefix, setPrefix] = useState('')
  const [retry, setRetry] = useState(0)
  const [tokens, setTokens] = useState<string[]>([])
  const [state, setState] = useState<Result>()
  const [pendingFile, setPendingFile] = useState<File>()
  const [removal, setRemoval] = useState<ObjectVersion[]>()
  const [selectObjects,setSelectObjects]=useState(false)
  const [selectedObjects,setSelectedObjects]=useState<ObjectVersion[]>([])
  const [removed,setRemoved]=useState<ObjectRemoval[]>()
  const [duplicate,setDuplicate]=useState<ObjectVersion>()
  const [details, setDetails] = useState<{key:string; info:ObjectInfo}>()
  const [downloading, setDownloading] = useState(false)
  const [working, setWorking] = useState(false)
  const [phase, setPhase] = useState<'sending' | 'pausing' | 'finishing' | 'unknown'>()
  const [confirmed, setConfirmed] = useState(0)
  const [hasSession, setHasSession] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const paused = useRef(false)
  const multipart = useRef<Multipart>(undefined)
  const cursor = tokens[tokens.length - 1]
  const key = JSON.stringify([profile.id, bucket, prefix, retry, cursor])
  const result = state?.key === key ? state : undefined
  const data = result && 'data' in result ? result.data : undefined
  const canWrite = credential?.allowWrites === true
  const busy = working || hasSession
  const uncertain = phase === 'unknown'
  const cloudflare = profile.credentials.find(item => item.provider === 'cloudflare')
  const matching = !!credential && !!cloudflare && credential.resource.toLowerCase() === cloudflare.resource.toLowerCase()
  const loadDomains = useCallback(() => storageApi.domains(profile.id, bucket), [bucket, profile.id])
  const fetchZones = useCallback((page: number) => dnsApi.zones(profile.id, page), [profile.id])
  const domainQuery = useProviderQuery(matching && bucket ? loadDomains : undefined)
  const domains = Array.isArray(domainQuery.data) ? domainQuery.data : []
  const activeDomain = servingOrigin(domains.find(domain => domain.domain === selection))
  // 手工源地址仅用于绑定它的默认存储桶；已知停用或待配置的域名不能走手工回退。
  const manual = credential?.bucket === bucket ? credential?.origin : undefined
  const manualDomain = manual ? domains.find(domain => publicObjectUrl(manual, 'check') === publicObjectUrl('https://' + domain.domain, 'check')) : undefined
  const publicOrigin = activeDomain ?? (!selection && (!manualDomain || servingOrigin(manualDomain))
    && (!matching || domainQuery.data !== undefined) ? manual : undefined)


  useEffect(() => () => { paused.current = true }, [])

  useEffect(() => {
    if (!credential || !bucket) return
    let active = true
    void storageApi.list(profile.id, bucket, prefix, cursor).then(
      data => { if (active) setState({key, data}) },
      problem => { if (active) setState({key, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [bucket, credential, cursor, key, prefix, profile.id])

  function move(next: string) {
    setPrefix(next); setTokens([]); resetSelection();setRemoved(undefined);setDetails(undefined);setPendingFile(undefined);setError('');setNotice('')
  }

  function resetSelection() {
    setRemoval(undefined);setSelectObjects(false);setSelectedObjects([]);setDuplicate(undefined)
  }

  async function copy(objectKey: string, markdown: boolean) {
    setError('')
    try {
      const url = publicOrigin && publicObjectUrl(publicOrigin, objectKey)
      if (!url) return
      await navigator.clipboard.writeText(markdown ? `![R2 image](${url})` : url)
      setNotice('Copied to clipboard')
    } catch { setError('Clipboard is unavailable in this window') }
  }

  function choose(file?: File) {
    if (!file || busy || !bucket || !canWrite) return
    setError('');setNotice('');resetSelection();setRemoved(undefined)
    if (file.size > maxUploadBytes) {
      setError('This file exceeds the multipart upload limit.')
      setPendingFile(undefined)
    } else setPendingFile(file)
  }

  async function uploaded(objectKey: string, file: File) {
    multipart.current = undefined
    setPhase(undefined); setConfirmed(0); setHasSession(false)
    setPendingFile(undefined)
    setTokens([]); setRetry(value => value + 1)
    if (publicOrigin) await copy(objectKey, file.type.startsWith('image/'))
    else setNotice('Upload completed.')
  }

  async function upload() {
    if (!pendingFile || !canWrite || working || uncertain) return
    setWorking(true); setError(''); setNotice('')
    paused.current = false
    const target = {id: profile.id, bucket, key: prefix + pendingFile.name}
    try {
      if (pendingFile.size <= partBytes) await storageApi.put(target, pendingFile)
      else {
        setPhase('sending')
        if (!multipart.current) {
          const ticket = await storageApi.begin(target, pendingFile.type)
          multipart.current = {target, ticket, parts: []}
          setHasSession(true)
        }
        const session = multipart.current
        const done = await sendParts(pendingFile, session.parts,
          (number, block) => storageApi.part(session.target, session.ticket.uploadId, number, block),
          () => paused.current,
          () => setConfirmed(session.parts.length))
        if (!done) { setPhase(undefined); return }
        setPhase('finishing')
        await storageApi.complete(session.target, session.ticket, session.parts)
      }
      await uploaded(target.key, pendingFile)
    } catch (problem) {
      setPhase(isUnknownUpload(problem) ? 'unknown' : undefined)
      setError(errorText(problem))
    }
    finally { setWorking(false) }
  }

  async function checkUpload() {
    const session = multipart.current
    if (!session || !pendingFile || working) return
    setWorking(true); setError('')
    try {
      if (await storageApi.verify(session.target, session.ticket.marker)) await uploaded(session.target.key, pendingFile)
      else setError('R2 has not confirmed this upload. Check again before replacing the file.')
    } catch (problem) { setError(errorText(problem)) }
    finally { setWorking(false) }
  }

  async function cancelUpload() {
    const session = multipart.current
    if (working || uncertain) return
    if (session) {
      setWorking(true); setError('')
      try { await storageApi.abort(session.target, session.ticket.uploadId) }
      catch (problem) { setError(errorText(problem)); return }
      finally { setWorking(false) }
    }
    multipart.current = undefined
    setConfirmed(0); setHasSession(false); setPendingFile(undefined); setPhase(undefined)
    if (session) setNotice('Upload cancelled.')
  }

  async function remove() {
    if (!removal || !canWrite || busy) return
    setWorking(true);setError('');setNotice('');setRemoved(undefined)
    try {
      const results=await storageApi.remove(profile.id,bucket,removal)
      const byKey=new Map(results.map(row=>[row.key,row.outcome]))
      setRemoved(removal.map(row=>({key:row.key,outcome:byKey.get(row.key)??'unverified'})))
    } catch (problem) { setError(errorText(problem)) }
    finally {setWorking(false);resetSelection();setDetails(undefined);setTokens([]);setRetry(value=>value+1)}
  }

  async function inspect(object: ObjectEntry) {
    if (busy) return
    setWorking(true); setDetails(undefined); setError(''); setNotice('')
    try { setDetails({key:object.key,info:await storageApi.info(profile.id,bucket,object.key)}) }
    catch (problem) { setError(errorText(problem)) }
    finally { setWorking(false) }
  }

  async function duplicateObject(destination:string) {
    if (!duplicate||!bucket||!canWrite||busy||!destination.trim()) return
    setWorking(true);setError('');setNotice('')
    try {
      await storageApi.copy(profile.id,bucket,duplicate,destination)
      setNotice('R2 object copied.');setDuplicate(undefined);setRetry(value=>value+1)
    } catch (problem) {
      setError(errorText(problem))
      if (isUnknownUpload(problem)) {setDuplicate(undefined);setRetry(value=>value+1)}
    }
    finally {setWorking(false)}
  }

  async function download() {
    if (!details?.info.etag || busy) return
    setWorking(true); setDownloading(true); setNotice(''); setError('')
    try {
      const saved = await storageApi.download(profile.id,bucket,details.key,details.info.etag)
      if (saved) setNotice('Object saved.')
    } catch (problem) { setError(errorText(problem)) }
    finally { setDownloading(false); setWorking(false) }
  }

  function browse(next:string) {
    if (busy) return
    if (next!==bucket) setSelection('')
    setBucket(next);move('');setRetry(value=>value+1)
  }
  const bucketManager=cloudflare && <Suspense fallback={<p aria-busy="true">{t('Loading R2 buckets…')}</p>}>
    <R2Buckets key={profile.id} id={profile.id} canWrite={cloudflare.allowWrites} inUse={busy}
      onOpen={matching?browse:undefined} onRemoved={name=>{if(name===bucket&&matching)browse('')}}/>
  </Suspense>
  if (!credential) return <section className="panel stack"><h2>{t('R2 objects')}</h2><p>{t('Connect an R2 S3 credential in settings.')}</p><div><Button onClick={onSettings}>{t('Profile settings')}</Button></div>{bucketManager}</section>
  return <section className="panel" onPaste={event => {
    const image = Array.from(event.clipboardData.files).find(file => file.type.startsWith('image/'))
    if (image && bucket && canWrite && !busy) {
      event.preventDefault()
      const extension = {'image/png':'png','image/jpeg':'jpg','image/webp':'webp','image/gif':'gif','image/avif':'avif'}[image.type] ?? 'bin'
      choose(new File([image], `clipboard-${Date.now()}.${extension}`, {type:image.type}))
    }
  }}>
    <div className="panel-head"><h2>{t('R2 objects')}</h2><Button disabled={busy || !bucket} onClick={() => {resetSelection();setDetails(undefined);setRetry(value => value + 1)}}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    {bucketManager}
    <form className="actions" onSubmit={event => {
      event.preventDefault()
      if (busy) return
      const next = String(new FormData(event.currentTarget).get('bucket') ?? '').trim()
      browse(next)
    }}>
      <label className="inline-label">{t('R2 bucket')}<input key={bucket} name="bucket" required maxLength={63} defaultValue={bucket} disabled={busy}/></label>
      <Button type="submit" disabled={busy}>{t('Browse bucket')}</Button>
    </form>
    {incomingFile && <div className="notice">
      <span>{t(incomingFile.source === 'clipboard' ? 'Clipboard image ready for review.' : incomingFile.source === 'menu-bar' ? 'Menu bar file ready for review.' : 'Shared file ready for review.')}</span>
      <Button disabled={!bucket || !canWrite || busy} onClick={() => { choose(incomingFile.file); onIncomingConsumed() }}>{t(incomingFile.source === 'clipboard' ? 'Review clipboard image' : 'Review upload destination')}</Button>
      <Button onClick={onIncomingConsumed}>{t(incomingFile.source === 'clipboard' ? 'Discard image' : 'Discard')}</Button>
    </div>}
    {bucket && <>
      <div className="actions list-pages"><Button disabled={busy || !prefix} onClick={() => move(prefix.replace(/[^/]+\/$/, ''))}>{t('Parent folder')}</Button><span className="tag">{bucket}/{prefix}</span></div>
      <R2Domains key={bucket} bucket={bucket} matching={matching} fetchZones={fetchZones}
        changeDomain={draft => storageApi.changeDomain(profile.id,bucket,draft)}
        result={domainQuery.data} refresh={domainQuery.refresh} busy={busy}
        selected={selection} select={setSelection} canWrite={cloudflare?.allowWrites === true}/>
      {publicOrigin && <p className="muted">{activeDomain ? t('Object links use {domain}.', {domain:activeDomain}) : t('Public links use the HTTPS origin configured in settings. Availability is not verified here.')}</p>}
      {canWrite && <label className="file-drop" onDragOver={event => event.preventDefault()} onDrop={event => {event.preventDefault(); choose(event.dataTransfer.files[0])}}>
        <ArrowDownToLine size={18}/>{t('Drop a file, choose a file, or paste an image')}<input type="file" disabled={busy} onChange={event => { choose(event.target.files?.[0]); event.target.value = '' }}/>
      </label>}
      {pendingFile && <div className="notice">
        <span>{t('Upload to {destination}?', {destination:bucket + '/' + prefix + pendingFile.name})}</span>
        {pendingFile.size > partBytes && <div>
          <p>{t('Keep this page open to pause and resume the upload.')}</p>
          {hasSession && <label>{t('{done} of {total} parts confirmed', {done:confirmed, total:Math.ceil(pendingFile.size / partBytes)})} <progress value={confirmed} max={Math.ceil(pendingFile.size / partBytes)}/></label>}
        </div>}
        {uncertain ? <Button disabled={working} onClick={() => void checkUpload()}>{t('Check upload result')}</Button> : <>
          <Button variant="default" disabled={working || !canWrite} onClick={() => void upload()}>{t(phase === 'finishing' ? 'Confirming upload…' : working ? 'Uploading…' : hasSession ? 'Resume upload' : 'Upload file')}</Button>
          {(phase === 'sending' || phase === 'pausing') && <Button disabled={phase === 'pausing'} onClick={() => {paused.current = true; setPhase('pausing')}}>{t(phase === 'pausing' ? 'Pausing after this part…' : 'Pause upload')}</Button>}
          <Button disabled={working} onClick={() => void cancelUpload()}>{t('Cancel')}</Button>
        </>}
      </div>}
      {!result && <p className="muted" aria-busy="true">{t('Loading objects…')}</p>}
      {result && 'error' in result && <p className="notice" role="alert">{t(result.error)}</p>}
      {canWrite&&!!data?.objects.some(version)&&!removal&&<div className="actions">
        {!selectObjects?<Button disabled={busy||!!duplicate} onClick={()=>{setSelectObjects(true);setRemoved(undefined);setPendingFile(undefined)}}>{t('Select R2 objects')}</Button>:<>
          <Button variant="danger" disabled={busy||!selectedObjects.length} onClick={()=>setRemoval(selectedObjects)}>{t('Review deletion of {count} objects',{count:selectedObjects.length})}</Button>
          <Button disabled={busy} onClick={resetSelection}>{t('Cancel')}</Button>
          <small>{t('Choose up to 25 objects on this page.')}</small>
        </>}
      </div>}
      {data?.prefixes.map(folder => <div className="record" key={folder}><Folder size={16}/><strong className="record-name">{folder.slice(prefix.length)}</strong><Button disabled={busy} onClick={() => move(folder)}>{t('Open folder')}</Button></div>)}
      {data?.objects.map(object => <div className="stack" key={object.key}><SwipeRow className="record dns-row" onLeft={publicOrigin ? () => void copy(object.key, false) : undefined}>
        {canWrite&&selectObjects&&version(object)&&<input type="checkbox" aria-label={t('Select {name}',{name:object.key})}
          checked={selectedObjects.some(row=>row.key===object.key)} disabled={busy||!!removal||(selectedObjects.length>=25&&!selectedObjects.some(row=>row.key===object.key))}
          onChange={event=>{const row=version(object);if(row) setSelectedObjects(previous=>event.target.checked?[...previous,row]:previous.filter(item=>item.key!==row.key))}}/>}
        <span className="record-name"><strong>{object.key.slice(prefix.length) || object.key}</strong><small>{object.size.toLocaleString(language)} {t('bytes')}</small></span>
        {publicOrigin && <><Button onClick={() => void copy(object.key,false)}>{t('Copy link')}</Button><Button onClick={() => void copy(object.key,true)}>{t('Copy Markdown')}</Button></>}
        <Button disabled={busy} aria-expanded={details?.key===object.key} onClick={()=>{if (details?.key===object.key) setDetails(undefined); else void inspect(object)}}>{t('Object details')}</Button>
        {canWrite && !selectObjects && !!version(object) && object.size<=maxDownloadBytes && <Button disabled={busy||!!removal||!!duplicate} onClick={()=>{
          setDuplicate(version(object));setPendingFile(undefined);setRemoved(undefined);setError('');setNotice('')
        }}>{t('Copy object')}</Button>}
        {canWrite && !selectObjects && <Button variant="danger" disabled={busy||!!removal||!!duplicate||!version(object)} onClick={() => {
          const row=version(object)
          if (row) {setRemoval([row]);setRemoved(undefined);setPendingFile(undefined)}
        }}>{t('Delete')}</Button>}
      </SwipeRow>{details?.key===object.key && <div className="notice">
        <span className="record-name">
          <small>{details.info.size == null ? t('Unknown') : details.info.size.toLocaleString(language)+' '+t('bytes')} · {details.info.contentType ?? t('Unknown')}</small>
          <small>{details.info.lastModified ?? '—'} · ETag {details.info.etag ?? '—'}</small>
        </span>
        <Button disabled={busy || !details.info.etag || (details.info.size ?? 0)>maxDownloadBytes} onClick={()=>void download()}>{t(downloading?'Downloading…':'Download object')}</Button>
        {(details.info.size ?? 0)>maxDownloadBytes && <small>{t('CFDeck downloads support objects up to 256 MiB.')}</small>}
      </div>}</div>)}
      {data && (tokens.length > 0 || data.cursor) && <div className="actions list-pages">
        <Button disabled={busy || !tokens.length} onClick={() => {resetSelection();setDetails(undefined);setTokens(tokens.slice(0,-1))}}>{t('Previous')}</Button>
        <span>{t('Page {page}', {page:tokens.length+1})}</span>
        <Button disabled={busy || !data.cursor || tokens.includes(data.cursor)} onClick={() => {if (data.cursor) {resetSelection();setDetails(undefined);setTokens([...tokens,data.cursor])}}}>{t('Next')}</Button>
      </div>}
      {data && !data.objects.length && !data.prefixes.length && <p className="muted">{t('No objects in this folder.')}</p>}
      {duplicate && <form className="notice stack" onSubmit={event=>{
        event.preventDefault();void duplicateObject(String(new FormData(event.currentTarget).get('destination')))
      }}>
        <strong>{t('Copy {key} in {bucket}',{key:duplicate.key,bucket})}</strong>
        <p>{t('The copy retains the contents and supported image types. It omits other metadata and does not overwrite existing objects.')}</p>
        <label>{t('Destination object key')}<input name="destination" required maxLength={1024} defaultValue={prefix} disabled={busy} autoComplete="off" autoCapitalize="none"/></label>
        <div className="actions">
          <Button type="submit" variant="default" disabled={!canWrite||busy}>{t('Create object copy')}</Button>
          <Button disabled={busy} onClick={()=>setDuplicate(undefined)}>{t('Cancel')}</Button>
        </div>
      </form>}
      {removal && <div className="notice stack">
        <strong>{t('Permanently delete from {bucket}?',{bucket})}</strong>
        <ul>{removal.map(item=><li className="record-name" key={item.key}>{item.key}</li>)}</ul>
        <p>{t('Stop other clients from writing these object names while deleting.')}</p>
        <div className="actions"><Button variant="danger" disabled={busy} onClick={()=>void remove()}>{t('Confirm deletion')}</Button><Button disabled={busy} onClick={()=>setRemoval(undefined)}>{t('Cancel')}</Button></div>
      </div>}
      {removed && <div className="notice stack" role="status"><strong>{t('Object deletion results')}</strong>
        <ul>{removed.map(item=><li className="record-name" key={item.key}>{item.key} · {t(removalLabel[item.outcome])}</li>)}</ul>
      </div>}
    </>}
    {error && <p className="notice" role="alert">{t(error)}</p>}
    {notice && <p role="status" className="muted">{t(notice)}</p>}
  </section>
}
