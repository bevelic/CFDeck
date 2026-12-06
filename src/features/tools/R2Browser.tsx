import { useEffect, useState } from 'react'
import { ArrowDownToLine, Folder, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText, type Profile } from '../../model/live'
import { partBytes, publicObjectUrl, storageApi, type ObjectEntry, type ObjectPage } from '../../model/storage'

type Result = { key: string; data: ObjectPage } | { key: string; error: string }

export function R2Browser({profile, onSettings}: {profile: Profile; onSettings: () => void}) {
  const { t, language } = useLanguage()
  const credential = profile.credentials.find(item => item.provider === 'r2')
  const [bucket, setBucket] = useState(credential?.bucket ?? '')
  const [prefix, setPrefix] = useState('')
  const [retry, setRetry] = useState(0)
  const [tokens, setTokens] = useState<string[]>([])
  const [state, setState] = useState<Result>()
  const [pendingFile, setPendingFile] = useState<File>()
  const [removal, setRemoval] = useState<ObjectEntry>()
  const [working, setWorking] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const cursor = tokens[tokens.length - 1]
  const key = JSON.stringify([profile.id, bucket, prefix, retry, cursor])
  const result = state?.key === key ? state : undefined
  const data = result && 'data' in result ? result.data : undefined
  const canWrite = credential?.allowWrites === true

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
    setPrefix(next); setTokens([]); setRemoval(undefined); setPendingFile(undefined); setError(''); setNotice('')
  }

  async function copy(objectKey: string, markdown: boolean) {
    setError('')
    try {
      const url = credential?.origin && publicObjectUrl(credential.origin, objectKey)
      if (!url) return
      await navigator.clipboard.writeText(markdown ? `![R2 image](${url})` : url)
      setNotice('Copied to clipboard')
    } catch { setError('Clipboard is unavailable in this window') }
  }

  function choose(file?: File) {
    if (!file || working || !bucket || !canWrite) return
    setError(''); setNotice(''); setRemoval(undefined)
    if (file.size > partBytes) {
      setError('Use multipart upload for files over 8 MiB.')
      setPendingFile(undefined)
    } else setPendingFile(file)
  }

  async function upload() {
    if (!pendingFile || !canWrite || working) return
    setWorking(true); setError(''); setNotice('')
    const objectKey = prefix + pendingFile.name
    try {
      await storageApi.put(profile.id, bucket, objectKey, pendingFile)
      setPendingFile(undefined)
      setTokens([]); setRetry(value => value + 1)
      if (credential?.origin) {
        await copy(objectKey, pendingFile.type.startsWith('image/'))
      } else setNotice('Upload completed.')
    } catch (problem) { setError(errorText(problem)) }
    finally { setWorking(false) }
  }

  async function remove() {
    if (!removal || !canWrite || working) return
    setWorking(true); setError(''); setNotice('')
    try {
      await storageApi.remove(profile.id, bucket, removal.key)
      setRemoval(undefined); setTokens([]); setRetry(value => value + 1); setNotice('Object deleted.')
    } catch (problem) { setError(errorText(problem)) }
    finally { setWorking(false) }
  }

  if (!credential) return <section className="panel"><h2>{t('R2 objects')}</h2><p>{t('Connect an R2 S3 credential in settings.')}</p><Button onClick={onSettings}>{t('Profile settings')}</Button></section>
  return <section className="panel" onPaste={event => {
    const image = Array.from(event.clipboardData.files).find(file => file.type.startsWith('image/'))
    if (image && bucket && canWrite && !working) {
      event.preventDefault()
      const extension = {'image/png':'png','image/jpeg':'jpg','image/webp':'webp','image/gif':'gif','image/avif':'avif'}[image.type] ?? 'bin'
      choose(new File([image], `clipboard-${Date.now()}.${extension}`, {type:image.type}))
    }
  }}>
    <div className="panel-head"><h2>{t('R2 objects')}</h2><Button disabled={working || !bucket} onClick={() => setRetry(value => value + 1)}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
    <form className="actions" onSubmit={event => {
      event.preventDefault()
      const next = String(new FormData(event.currentTarget).get('bucket') ?? '').trim()
      setBucket(next); move(''); setRetry(value => value + 1)
    }}>
      <label className="inline-label">{t('R2 bucket')}<input name="bucket" required maxLength={63} defaultValue={bucket} disabled={working}/></label>
      <Button type="submit" disabled={working}>{t('Browse bucket')}</Button>
    </form>
    {bucket && <>
      <div className="actions list-pages"><Button disabled={working || !prefix} onClick={() => move(prefix.replace(/[^/]+\/$/, ''))}>{t('Parent folder')}</Button><span className="tag">{bucket}/{prefix}</span></div>
      {credential.origin && <p className="muted">{t('Public links use the HTTPS origin configured in settings. Availability is not verified here.')}</p>}
      {canWrite && <label className="file-drop" onDragOver={event => event.preventDefault()} onDrop={event => {event.preventDefault(); choose(event.dataTransfer.files[0])}}>
        <ArrowDownToLine size={18}/>{t('Drop a file, choose a file, or paste an image')}<input type="file" disabled={working} onChange={event => { choose(event.target.files?.[0]); event.target.value = '' }}/>
      </label>}
      {pendingFile && <div className="notice">
        <span>{t('Upload to {destination}?', {destination:bucket + '/' + prefix + pendingFile.name})}</span>
        <Button variant="default" disabled={working} onClick={() => void upload()}>{t(working ? 'Uploading…' : 'Upload file')}</Button>
        <Button disabled={working} onClick={() => setPendingFile(undefined)}>{t('Cancel')}</Button>
      </div>}
      {!result && <p className="muted" aria-busy="true">{t('Loading objects…')}</p>}
      {result && 'error' in result && <p className="notice" role="alert">{t(result.error)}</p>}
      {data?.prefixes.map(folder => <div className="record" key={folder}><Folder size={16}/><strong className="record-name">{folder.slice(prefix.length)}</strong><Button disabled={working} onClick={() => move(folder)}>{t('Open folder')}</Button></div>)}
      {data?.objects.map(object => <div className="record dns-row" key={object.key}>
        <span className="record-name"><strong>{object.key.slice(prefix.length) || object.key}</strong><small>{object.size.toLocaleString(language)} {t('bytes')}</small></span>
        {credential.origin && <><Button onClick={() => void copy(object.key,false)}>{t('Copy link')}</Button><Button onClick={() => void copy(object.key,true)}>{t('Copy Markdown')}</Button></>}
        {canWrite && <Button variant="danger" disabled={working} onClick={() => {setRemoval(object); setPendingFile(undefined)}}>{t('Delete')}</Button>}
      </div>)}
      {data && (tokens.length > 0 || data.cursor) && <div className="actions list-pages">
        <Button disabled={working || !tokens.length} onClick={() => {setRemoval(undefined); setTokens(tokens.slice(0,-1))}}>{t('Previous')}</Button>
        <span>{t('Page {page}', {page:tokens.length+1})}</span>
        <Button disabled={working || !data.cursor || tokens.includes(data.cursor)} onClick={() => {if (data.cursor) {setRemoval(undefined); setTokens([...tokens,data.cursor])}}}>{t('Next')}</Button>
      </div>}
      {data && !data.objects.length && !data.prefixes.length && <p className="muted">{t('No objects in this folder.')}</p>}
      {removal && <div className="notice"><span>{t('Confirm deletion of {name}.', {name:bucket + '/' + removal.key})}</span>
        <Button variant="danger" disabled={working} onClick={() => void remove()}>{t('Confirm deletion')}</Button><Button disabled={working} onClick={() => setRemoval(undefined)}>{t('Cancel')}</Button></div>}
    </>}
    {error && <p className="notice" role="alert">{t(error)}</p>}
    {notice && <p role="status" className="muted">{t(notice)}</p>}
  </section>
}
