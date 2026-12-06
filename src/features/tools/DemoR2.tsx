import { useState } from 'react'
import { ArrowDownToLine, Folder } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { SwipeRow } from '../../components/SwipeRow'
import { Button } from '../../components/ui/button'
import { demoR2Domain, demoR2Folder, zones, type DemoState } from '../../demo/scenario'
import { maxUploadBytes, publicObjectUrl, servingOrigin, type IncomingFile } from '../../model/storage'
import { R2Domains } from './R2Domains'

const bucket = 'demo-assets'
const fetchZones = async () => ({ items:zones, totalPages:1 })

export function DemoR2({ demo, update, incomingFile, consume }: {
  demo: DemoState; update: (next: Partial<DemoState>) => void; incomingFile?: IncomingFile; consume: () => void
}) {
  const { t, language } = useLanguage()
  const [prefix,setPrefix] = useState('')
  const [selection,select] = useState('')
  const [pending,setPending] = useState<File>()
  const [removal,setRemoval] = useState('')
  const [notice,setNotice] = useState('')
  const root = servingOrigin(selection
    ? demo.r2Domains.find(item => item.domain === selection)
    : demo.r2Domains.find(item => servingOrigin(item)))
  const {folders,objects} = demoR2Folder(demo.objects,prefix)

  function move(next: string) {
    setPrefix(next); setPending(undefined); setRemoval(''); setNotice('')
  }

  function choose(file?: File) {
    if (!file) return
    setRemoval(''); setNotice('')
    if (file.size > maxUploadBytes) {setNotice('This file exceeds the multipart upload limit.');setPending(undefined);return}
    setPending(file)
  }

  async function copy(value: string, success = 'Copied to clipboard') {
    try { await navigator.clipboard.writeText(value); setNotice(success) }
    catch { setNotice('Clipboard is unavailable in this window') }
  }

  function upload() {
    if (!pending) return
    const key = prefix + pending.name
    if (demo.objects.some(item => item.key === key)) {setNotice('The resource changed or already exists.');return}
    update({objects:[...demo.objects,{key,size:pending.size}]})
    const url = root && publicObjectUrl(root,key)
    setPending(undefined); setNotice('Sample upload completed.')
    if (url && pending.type.startsWith('image/')) void copy(`![R2 image](${url})`,'Sample upload completed. Markdown copied.')
  }

  return <section className="panel" onPaste={event => {
    const image = Array.from(event.clipboardData.files).find(file => file.type.startsWith('image/'))
    if (image) {event.preventDefault();choose(image)}
  }}>
    <div className="panel-head"><h2>{t('R2 objects')}</h2><span className="eyebrow">{t('SYNTHETIC')}</span></div>
    <div className="actions list-pages"><Button disabled={!prefix} onClick={() => move(prefix.replace(/[^/]+\/$/,''))}>{t('Parent folder')}</Button><span className="tag">{bucket}/{prefix}</span></div>
    <R2Domains bucket={bucket} result={demo.r2Domains} selected={selection} select={select} matching canWrite busy={false} demo
      fetchZones={fetchZones} refresh={() => {}} changeDomain={async change => update({r2Domains:demoR2Domain(demo.r2Domains,change)})}/>
    {root && <p className="muted">{t('Object links use {domain}.',{domain:root})}</p>}
    {incomingFile && <div className="notice">
      <span>{t('File ready for review.')}</span>
      <Button onClick={() => {choose(incomingFile.file);consume()}}>{t('Review upload destination')}</Button>
      <Button onClick={consume}>{t('Discard')}</Button>
    </div>}
    <label className="file-drop" onDragOver={event => event.preventDefault()} onDrop={event => {event.preventDefault();choose(event.dataTransfer.files[0])}}>
      <ArrowDownToLine size={18}/>{t('Drop a file, choose a file, or paste an image')}
      <input type="file" onChange={event => {choose(event.target.files?.[0]);event.target.value = ''}}/>
    </label>
    {pending && <div className="notice" role="group" aria-label={t('Review upload destination')}>
      <span>{t('Simulate upload to {destination}?',{destination:bucket + '/' + prefix + pending.name})}</span>
      <Button variant="default" onClick={upload}>{t('Upload file')}</Button><Button onClick={() => setPending(undefined)}>{t('Cancel')}</Button>
    </div>}
    {folders.map(folder => <div key={folder} className="record"><Folder size={16}/><strong className="record-name">{folder.slice(prefix.length)}</strong>
      <Button onClick={() => move(folder)}>{t('Open folder')}</Button>
    </div>)}
    {objects.map(object => {
      const url = root && publicObjectUrl(root,object.key)
      return <SwipeRow className="record dns-row" key={object.key} onLeft={url ? () => void copy(url) : undefined}>
        <span className="record-name"><strong>{object.key.slice(prefix.length)}</strong><small>{object.size.toLocaleString(language)} {t('bytes')}</small></span>
        {url && <><Button onClick={() => void copy(url)}>{t('Copy sample link')}</Button>
          <Button onClick={() => void copy(`![R2 image](${url})`)}>{t('Copy Markdown')}</Button></>}
        <Button variant="danger" onClick={() => {setRemoval(object.key);setPending(undefined)}}>{t('Delete')}</Button>
      </SwipeRow>
    })}
    {!folders.length && !objects.length && <p className="muted">{t('No objects in this folder.')}</p>}
    {removal && <div className="notice">
      <span>{t('Confirm deletion of {name}.',{name:bucket + '/' + removal})}</span>
      <Button variant="danger" onClick={() => {
        update({objects:demo.objects.filter(item => item.key !== removal)})
        setRemoval(''); setNotice('Sample object deleted.')
      }}>{t('Confirm deletion')}</Button><Button onClick={() => setRemoval('')}>{t('Cancel')}</Button>
    </div>}
    {notice && <p className="notice" role="status">{t(notice)}</p>}
  </section>
}
