import { useCallback, useState, type FormEvent } from 'react'
import { Button } from '../../components/ui/button'
import { useLanguage } from '../../components/Language'
import { errorText, type Profile } from '../../model/live'
import { audioLimit, freeDailyNeurons, localNeuronStore, recordNeurons, utcDay, workerAiApi, type Embedding, type Transcript } from '../../model/workersAi'
import { useDailyNeurons } from '../../model/useDailyNeurons'
import { useProviderQuery } from '../../model/useProviderQuery'
import { Pagination } from '../../components/Pagination'

type Run = { kind: 'embed'; text: string } | { kind: 'whisper'; audio?: File }
type Result = { kind: 'embed'; data: Embedding } | { kind: 'whisper'; data: Transcript }

export function WorkersAi({ profile, onSettings }: { profile?: Profile; onSettings?: () => void }) {
  const { t } = useLanguage()
  const live = Boolean(profile)
  const [mode, setMode] = useState<Run['kind']>('embed')
  const [text, setText] = useState('')
  const [file, setFile] = useState<File>()
  const [pending, setPending] = useState<Run>()
  const [result, setResult] = useState<Result>()
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const credential = profile?.credentials.find(item => item.provider === 'cloudflare')
  const canRun = !live || Boolean(credential?.allowWrites)

  function review(event: FormEvent) {
    event.preventDefault()
    setNotice('')
    const bytes = new TextEncoder().encode(text.trim()).length
    if (mode === 'embed' && (!bytes || bytes > 8192)) { setNotice('Enter text between 1 and 8,192 UTF-8 bytes.'); return }
    if (mode === 'whisper' && ((live && !file) || (file && (!file.size || file.size > audioLimit || !/\.wav$/i.test(file.name))))) {
      setNotice('Choose a WAV file up to 2 MiB.'); return
    }
    setPending(mode === 'embed' ? { kind: mode, text: text.trim() } : { kind: mode, audio: file })
  }

  async function run() {
    if (!pending || busy || !canRun) return
    setBusy(true); setResult(undefined); setNotice('')
    try {
      if (pending.kind === 'embed') {
        // Demo 仅返回固定合成向量，不暗示已对输入运行模型。
        const data = profile ? await workerAiApi.embed(profile.id, pending.text)
          : { dimensions: 768, vector: Array.from({ length: 768 }, (_, i) => Number((Math.sin(i + 1) * .05).toFixed(6))) }
        setResult({ kind: 'embed', data })
      } else {
        if (profile && !pending.audio) throw new Error('Choose a WAV file up to 2 MiB.')
        const data = profile && pending.audio ? await workerAiApi.transcribe(profile.id, pending.audio) : { text: 'Harbor tunnel is ready. The deployment is healthy.' }
        setResult({ kind: 'whisper', data })
      }
    } catch (error) { setNotice(errorText(error)) }
    finally { setPending(undefined); setBusy(false) }
  }

  async function copyResult() {
    if (!result) return
    try {
      await navigator.clipboard.writeText(result.kind === 'embed' ? JSON.stringify(result.data.vector) : result.data.text)
      setNotice('Copied to clipboard')
    } catch { setNotice('Clipboard is unavailable in this window') }
  }

  return <section className="panel" aria-labelledby="workers-ai-title">
    <div className="panel-head"><h2 id="workers-ai-title">Workers AI</h2>{!profile && <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    <Allowance profile={credential ? profile : undefined} demo={!live}/>
    {!canRun && <>
      <p className="muted">{t(credential ? 'Enable confirmed writes in settings to run AI requests that may consume quota.' : 'Connect a Cloudflare credential in settings.')}</p>
      <Button onClick={onSettings}>{t('Profile settings')}</Button>
    </>}
    <form className="settings-form" onSubmit={review}>
      <label>{t('Model')}<select value={mode} disabled={busy || !!pending} onChange={event => {
        setMode(event.target.value === 'whisper' ? 'whisper' : 'embed')
        setResult(undefined); setFile(undefined); setNotice('')
      }}>
        <option value="embed">{t('BGE · Text embeddings')}</option>
        <option value="whisper">{t('Whisper · Audio transcription')}</option>
      </select></label>
      {mode === 'embed' ? <label>{t('Input text')}<textarea value={text} required maxLength={8192} rows={3}
        disabled={!canRun || busy || !!pending} onChange={event => setText(event.target.value)} placeholder={t('Enter text to embed…')}/></label>
        : <label>{t('WAV audio · 2 MiB maximum')}<input type="file" accept=".wav,audio/wav" disabled={!canRun || busy || !!pending}
          onChange={event => setFile(event.target.files?.[0])}/></label>}
      {mode === 'embed' && !live && <Button type="button" disabled={busy || !!pending} onClick={() => setText('A small dashboard for edge infrastructure.')}>{t('Use sample text')}</Button>}
      <Button variant="default" type="submit" disabled={!canRun || busy || !!pending}>{t('Review input')}</Button>
    </form>
    {pending && <div className="notice" role="group" aria-label={t('Confirm inference')}>
      <div className="record-name"><strong>{t('Confirm inference')}</strong><small>{t(live
        ? 'CFDeck will send this input to Cloudflare. This request may consume quota and is not retried automatically.'
        : 'This returns a fixed example. No text or audio leaves this device.')}</small>
        <small>{pending.kind === 'embed' ? '@cf/baai/bge-base-en-v1.5' : '@cf/openai/whisper'}{pending.kind === 'whisper' && pending.audio ? ' · ' + pending.audio.name : ''}</small>
      </div>
      <Button variant="default" disabled={busy} onClick={() => void run()}>{t(busy ? 'Running model…' : 'Run model')}</Button>
      <Button disabled={busy} onClick={() => setPending(undefined)}>{t('Cancel')}</Button>
    </div>}
    {result && <div className="record" role="status">
      <span className="record-name">
        <strong>{result.kind === 'embed' ? t('{count} dimensions', { count: result.data.dimensions }) : t('Transcription')}</strong>
        {result.kind === 'embed' ? <small className="mono">{result.data.vector.slice(0, 6).map(value => value.toFixed(5)).join(', ')} …</small>
          : <span className="ai-transcript">{result.data.text || t('No speech was returned.')}</span>}
      </span>
      <Button onClick={() => void copyResult()}>{t(result.kind === 'embed' ? 'Copy vector' : 'Copy transcription')}</Button>
    </div>}
    {notice && <p className="notice" role="status">{t(notice)}</p>}
    {profile && credential && <ModelCatalog profileId={profile.id}/>}
  </section>
}

function ModelCatalog({profileId}: {profileId:string}) {
  const {t}=useLanguage()
  const [open,setOpen]=useState(false)
  const [search,setSearch]=useState('')
  const [page,setPage]=useState(1)
  const load=useCallback(()=>workerAiApi.catalog(profileId,search,page),[profileId,search,page])
  const query=useProviderQuery(open?load:undefined)
  const data=query.data
  return <div className="stack">
    <div className="panel-head"><h3>{t('Workers AI model catalog')}</h3>
      <Button aria-expanded={open} onClick={()=>setOpen(value=>!value)}>{t(open?'Close':'Browse models')}</Button></div>
    {open && <>
      <form className="actions" onSubmit={event=>{
        event.preventDefault()
        const value=String(new FormData(event.currentTarget).get('model')??'').trim()
        setPage(1);setSearch(value)
        if (value===search && page===1) query.refresh()
      }}>
        <label className="inline-label">{t('Search models')}<input name="model" defaultValue={search} maxLength={100}/></label>
        <Button type="submit">{t('Search')}</Button>
      </form>
      <p className="muted">{t('Browse the catalog without running a model. This app can run the two models in the debugger above.')}</p>
      {typeof data==='string' ? <p role="alert">{t(data)}</p> : data ? <>
        {data.items.map(model=><div className="record" key={model.name}><span className="record-name"><strong>{model.name}</strong>
          {model.description&&<small>{model.description}</small>}</span></div>)}
        {!data.items.length && <p>{t('No matching models returned.')}</p>}
        <Pagination page={page} total={data.totalPages} count={data.items.length} pageSize={15} onPage={setPage}/>
      </> : <p aria-busy="true">{t('Loading model catalog…')}</p>}
    </>}
  </div>
}

function Allowance({ profile, demo }: { profile?: Profile; demo: boolean }) {
  const { t, language } = useLanguage()
  const [nonce, setNonce] = useState(0)
  const [message, setMessage] = useState('')
  const number = new Intl.NumberFormat(language, { maximumFractionDigits: 1 })
  const usage = useDailyNeurons(profile?.id)
  const used = demo ? 1880 : usage.used
  return <div className="stack">
    <div className="record">
      <span className="record-name"><strong>{t('Workers AI allowance')}</strong>
        <small>{t('10,000 free Neurons per day · resets at 00:00 UTC')}</small>
        <small>{demo ? t('SYNTHETIC') : t(usage.automatic !== undefined ? 'Today UTC · Cloudflare analytics may lag'
          : used !== undefined ? 'Manually recorded from the Cloudflare dashboard'
          : usage.loading ? 'Loading usage…' : 'No automatic usage returned for today.')}</small></span>
      <span className="mono" aria-busy={usage.loading || undefined}>{used === undefined ? '—' : t('{count} free Neurons remaining', { count: number.format(Math.max(0, freeDailyNeurons - used)) })}</span>
      {profile && <Button onClick={usage.refresh}>{t('Refresh usage')}</Button>}
    </div>
    {usage.error && <p className="muted" role="status">{t(usage.error)}</p>}
    {profile && usage.automatic === undefined && !usage.loading && <form key={usage.day} className="actions" onSubmit={event => {
      event.preventDefault()
      const form = event.currentTarget
      const value = new FormData(form).get('neurons')
      if (typeof value !== 'string' || !value.trim() || !recordNeurons(localNeuronStore(), profile.id, utcDay(), Number(value))) {
        setMessage('Unable to save usage on this device.'); return
      }
      setMessage('Today’s dashboard usage was recorded.')
      usage.setDay(utcDay())
      setNonce(current => current + 1)
    }}>
      <div className="field"><label htmlFor="ai-neurons">{t('Neurons used today · UTC')}</label>
        <input key={nonce} id="ai-neurons" name="neurons" type="number" min={0} step={1} defaultValue={used} required/></div>
      <Button type="submit">{t('Record dashboard usage')}</Button>
    </form>}
    {message && <p className="muted" role="status">{t(message)}</p>}
  </div>
}
