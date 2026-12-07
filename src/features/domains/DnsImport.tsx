import { useRef, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { dnsApi, type DnsImportPreview } from '../../model/dns'
import { errorText } from '../../model/live'

const maxSize = 256 * 1024

export function DnsImport({id,zone,onUpdated}: {id:string;zone:string;onUpdated:()=>void}) {
  const {t}=useLanguage()
  const picker=useRef<HTMLInputElement>(null)
  const [file,setFile]=useState<File>()
  const [plan,setPlan]=useState<{text:string;preview:DnsImportPreview}>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [result,setResult]=useState<{added:number;parsed:number;partial:boolean}>()

  async function preview() {
    if (busy||!file) return
    setPlan(undefined);setError('');setResult(undefined)
    if (!file.size||file.size>maxSize) {setError('Choose a BIND file up to 256 KiB.');return}
    setBusy(true)
    try {
      const bytes=await file.arrayBuffer()
      let text:string
      try {text=new TextDecoder('utf-8',{fatal:true}).decode(bytes)}
      catch {setError('The BIND file must use UTF-8 encoding.');return}
      setPlan({text,preview:await dnsApi.previewImport(id,zone,text)})
    } catch (problem) {setError(errorText(problem))}
    finally {setBusy(false)}
  }
  async function apply() {
    if (busy||!plan?.preview.fingerprint) return
    setBusy(true);setError('')
    try {
      const {recsAdded,totalRecordsParsed}=await dnsApi.applyImport(id,zone,plan.text,plan.preview.fingerprint)
      setResult({added:recsAdded,parsed:totalRecordsParsed,partial:recsAdded!==plan.preview.records.length||recsAdded!==totalRecordsParsed})
      setFile(undefined)
      if (picker.current) picker.current.value=''
    } catch (problem) {setError(errorText(problem))}
    finally {setPlan(undefined);setBusy(false);onUpdated()}
  }
  return <details className="panel stack">
    <summary>{t('Import DNS zone')}</summary>
    <div className="stack">
      <p>{t('Import into unused DNS names. New records use DNS-only mode, which can expose origin addresses. File comments and tags are ignored. Remove SOA and apex nameservers first.')}</p>
      <label className="dns-import-file">{t('BIND zone file')}<input ref={picker} type="file" accept=".zone,.txt,.bind,text/plain" disabled={busy}
        onChange={event=>{setFile(event.target.files?.[0]);setPlan(undefined);setError('');setResult(undefined)}}/></label>
      <div><Button disabled={busy||!file} onClick={()=>void preview()}>{t('Preview DNS import')}</Button></div>
      {error && <p role="alert">{t(error)}</p>}
      {plan && <div className="notice stack">
        <strong>{t('Review {count} records for {zone}',{count:plan.preview.records.length,zone:plan.preview.zone})}</strong>
        <ul>{plan.preview.records.map((row,index)=><li className="record-name" key={index}>
          <span>{row.kind} · {row.name} · {row.ttl}s · {row.content}</span>
          {row.blocked && <div>{t(row.blocked)}</div>}
        </li>)}</ul>
        {!plan.preview.fingerprint && <p>{t('Fix the conflicts in the file and preview again. No records were changed.')}</p>}
        <div className="actions">
          {plan.preview.fingerprint && <Button variant="default" disabled={busy} onClick={()=>void apply()}>{t('Confirm DNS import')}</Button>}
          <Button disabled={busy} onClick={()=>setPlan(undefined)}>{t('Cancel')}</Button>
        </div>
      </div>}
      {result && <p role="status">
        {t('Cloudflare added {added} of {parsed} records it parsed.',{added:result.added,parsed:result.parsed})}
        {result.partial && <> {t('The result differed from the preview. Check current DNS records before importing again.')}</>}
      </p>}
    </div>
  </details>
}
