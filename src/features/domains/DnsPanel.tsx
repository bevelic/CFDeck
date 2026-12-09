import { useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Cloud, Plus, X } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { SwipeRow } from '../../components/SwipeRow'
import { fuzzy } from '../../demo/scenario'
import { canProxy, isEditable, isStructured, recordOwnerName, recordTypes, type DnsChange, type DnsData, type DnsInput, type DnsRow } from '../../model/dns'
import { errorText } from '../../model/live'
import type { RecordType, Zone } from '../../model/types'

type Editor = 'new' | { row: DnsRow; delete?: boolean }
type Props = {
  zone: Zone
  rows: DnsRow[]
  demo?: boolean
  writes?: boolean
  searchGroup?: boolean
  endSearch?: () => void
  onSettings?: () => void
  change: (change: DnsChange) => Promise<unknown>
}

export function DnsPanel({ zone, rows, demo, writes, searchGroup, change, endSearch, onSettings }: Props) {
  const { t } = useLanguage()
  const [filter, setFilter] = useState('')
  const [typeFilter, setTypeFilter] = useState('')
  const [editor, setEditor] = useState<Editor>()
  const [busy, setBusy] = useState(false)
  const [optimistic, setOptimistic] = useState<{ id: string; proxied: boolean }>()
  const [error, setError] = useState('')
  const [saved, setSaved] = useState(false)
  const editable = Boolean(demo || writes)
  const selected = editor && editor !== 'new' ? editor.row : undefined

  async function perform(operation: DnsChange) {
    setError(''); setSaved(false); setBusy(true)
    if (operation.operation === 'proxy') setOptimistic({ id: operation.id, proxied: operation.enabled })
    try { await change(operation); setEditor(undefined); setSaved(true) }
    catch (problem) { setError(errorText(problem)) }
    finally { setOptimistic(undefined); setBusy(false) }
  }

  const visible = rows.filter(row => (!typeFilter || row.type === typeFilter)
    && fuzzy(filter, [row.name, row.type, row.content].filter(Boolean).join(' ')))
  const actionsFor = (row: DnsRow) => editable && (demo || Boolean(row.modifiedOn))

  function edit(next: Editor) { setEditor(next); setError(''); setSaved(false) }
  return <section className="panel">
    <div className="panel-head"><h2>{searchGroup ? zone.name : t('DNS records')}</h2>
      {editable && !searchGroup && <Button variant="default" disabled={busy} onClick={() => edit('new')}><Plus size={15}/>{t('Add record')}</Button>}
    </div>
    {endSearch && <div className="notice"><span>{t('Showing a record from search.')}</span><Button onClick={endSearch}>{t('Show all records')}</Button></div>}
    {demo && <div className="actions dns-filters">
      <label className="inline-label">{t('Filter loaded records')}<input type="search" value={filter} onChange={event => setFilter(event.target.value)}/></label>
      <label className="inline-label">{t('Type')}<select value={typeFilter} onChange={event => setTypeFilter(event.target.value)}>
        <option value="">{t('All types')}</option>
        {[...new Set([...recordTypes, ...rows.map(row => row.type)])].map(type => <option key={type}>{type}</option>)}
      </select></label>
    </div>}
    {!editable && !searchGroup && <div className="actions domain-write-help"><p className="muted">{t('To edit records, use a token with DNS Write and allow changes in Settings.')}</p>
      {onSettings && <Button variant="ghost" onClick={onSettings}>{t('Profile settings')}</Button>}</div>}
    {visible.length === 0 && <p className="muted">{t('No matching DNS records.')}</p>}
    {visible.map(row => {
      const proxied = optimistic?.id === row.id ? optimistic.proxied : row.proxied
      const toggle = () => void perform({ operation: 'proxy', id: row.id, revision: row.modifiedOn ?? '', enabled: !proxied })
      return <SwipeRow key={row.id} className="record dns-row" onRight={row.proxiable && actionsFor(row) && !busy ? toggle : undefined}>
        <span className="tag">{row.type}</span>
        <span className="record-name"><strong>{row.name}</strong><small>{row.content || t('Structured record')} · TTL {row.ttl === 1 ? t('Auto') : row.ttl}</small>
          {(row.comment || !!row.tags?.length) && <small>{[row.comment,...(row.tags ?? [])].filter(Boolean).join(' · ')}</small>}
        </span>
        <div className="actions">
          {row.proxiable && actionsFor(row)
            ? <Button variant={proxied ? 'default' : 'outline'} aria-pressed={Boolean(proxied)} disabled={busy} onClick={toggle}><Cloud size={15}/>{t(proxied ? 'Proxied' : 'DNS only')}</Button>
            : <span className="tag">{t(proxied ? 'Proxied' : 'DNS only')}</span>}
          {actionsFor(row) && isEditable(row.type) && (isStructured(row.type) ? row.data != null : row.content != null) && <Button disabled={busy} onClick={() => edit({row})}>{t('Edit')}</Button>}
          {actionsFor(row) && <Button variant="danger" disabled={busy} onClick={() => edit({row, delete: true})}>{t('Delete')}</Button>}
        </div>
      </SwipeRow>
    })}
    {!editor && error && <p role="alert" className="notice">{t(error)}</p>}
    {saved && <p role="status" className="muted">{t(demo ? 'Demo DNS updated' : 'DNS change confirmed by Cloudflare.')}</p>}
    <Dialog.Root open={Boolean(editor)} onOpenChange={open => { if (!open && !busy) setEditor(undefined) }}>
      {editor && <Dialog.Portal><Dialog.Overlay className="dialog-overlay"/>
        <Dialog.Content className="dns-drawer">
          <div className="panel-head"><Dialog.Title>{t(editor === 'new' ? 'Add record' : editor.delete ? 'Delete DNS record' : 'Edit DNS record')}</Dialog.Title>
            <Dialog.Close asChild><Button variant="ghost" disabled={busy} aria-label={t('Close')}><X size={17}/></Button></Dialog.Close></div>
          <Dialog.Description className="muted">{zone.name}</Dialog.Description>
          {editor !== 'new' && editor.delete ? <>
            <p>{t('Delete {type} record {name}?', {type: editor.row.type, name: editor.row.name})}</p>
            <div className="actions"><Button variant="danger" disabled={busy} onClick={() => { if (selected) void perform({operation:'delete', id: selected.id, revision: selected.modifiedOn ?? ''}) }}>{t('Confirm deletion')}</Button></div>
          </> : <DnsForm key={selected?.id ?? 'new'} zoneName={zone.name} row={selected} busy={busy} submit={record => {
            void perform(selected ? { operation: 'edit', id: selected.id, revision: selected.modifiedOn ?? '', record } : { operation:'create', record })
          }}/>}
          {error && <p role="alert" className="notice">{t(error)}</p>}
        </Dialog.Content>
      </Dialog.Portal>}
    </Dialog.Root>
  </section>
}

function DnsForm({ row, zoneName, busy, submit }: { row?: DnsRow; zoneName: string; busy: boolean; submit: (record: DnsInput) => void }) {
  const { t } = useLanguage()
  const [type, setType] = useState<RecordType>(row && isEditable(row.type) ? row.type : 'A')
  const [proxied, setProxied] = useState(Boolean(row?.proxied))
  const [name, setName] = useState(row?.name ?? '@')
  const owner = recordOwnerName(name, zoneName)
  const isProxied = canProxy(type) && proxied
  const read = (key:string, fallback:string|number='') => {
    const value = row?.data?.[key]
    return typeof value === 'number' || typeof value === 'string' ? value : fallback
  }
  return <form className="settings-form dns-form" onSubmit={event => {
    event.preventDefault()
    const fields = new FormData(event.currentTarget)
    const value = (key:string) => String(fields.get(key) ?? '')
    const number = (key:string) => Number(value(key))
    let data: DnsData|undefined
    if (type === 'CAA') data={flags:number('flags'),tag:value('tag').trim(),value:value('value')}
    if (type === 'SRV') data={priority:number('data-priority'),weight:number('weight'),port:number('port'),target:value('target').trim()}
    if (type === 'HTTPS' || type === 'SVCB') data={priority:number('data-priority'),target:value('target').trim(),value:value('value')}
    const comment = value('comment')
    const tags = [...new Set(value('tags').split(/\r?\n/).map(tag=>tag.trim()).filter(Boolean))]
    submit({
      data,
      comment: comment !== (row?.comment ?? '') ? comment : undefined,
      tags: JSON.stringify(tags) !== JSON.stringify(row?.tags ?? []) ? tags : undefined,
      type, name: String(fields.get('name') ?? ''), content: String(fields.get('content') ?? ''),
      ttl: isProxied ? 1 : Number(fields.get('ttl')),
      priority: type === 'MX' ? Number(fields.get('priority')) : undefined,
      proxied: canProxy(type) && row?.proxiable !== false ? isProxied : undefined,
    })
  }}>
    <label>{t('Type')}<select value={type} disabled={!!row || busy} onChange={event => setType(event.target.value as RecordType)}>{recordTypes.map(item => <option key={item}>{item}</option>)}</select></label>
    <label>{t('Record name')}<input name="name" maxLength={254} value={name} onChange={event => setName(event.target.value)}
      aria-describedby="dns-name-help" spellCheck={false} autoCapitalize="none" required disabled={busy}/></label>
    <p id="dns-name-help" className="muted">{t('Enter @, a short hostname such as test, or a full name in this zone.')}
      {owner && owner !== name.trim() && <> {t('Record will be saved as {name}.', {name: owner})}</>}</p>
    {!isStructured(type) && <label>{t('Record content')}<input name="content" maxLength={4096} defaultValue={row?.content ?? ''} required disabled={busy}/></label>}
    {type === 'CAA' && <div className="stack">
      <label>{t('CAA flags')}<input name="flags" type="number" min={0} max={255} defaultValue={read('flags',0)} required disabled={busy}/></label>
      <label>{t('CAA property')}<input name="tag" maxLength={15} defaultValue={read('tag','issue')} required disabled={busy}/></label>
      <label>{t('CAA value')}<input name="value" maxLength={4096} defaultValue={read('value')} disabled={busy}/></label>
    </div>}
    {(type === 'SRV' || type === 'HTTPS' || type === 'SVCB') && <div className="stack">
      <label>{t('Priority')}<input name="data-priority" type="number" min={0} max={65535} defaultValue={read('priority',1)} required disabled={busy}/></label>
      <label>{t('Target hostname')}<input name="target" maxLength={253} defaultValue={read('target',type === 'SRV' ? '' : '.')} required disabled={busy}/></label>
      {type === 'SRV' ? <>
        <label>{t('Weight')}<input name="weight" type="number" min={0} max={65535} defaultValue={read('weight',0)} required disabled={busy}/></label>
        <label>{t('Port')}<input name="port" type="number" min={0} max={65535} defaultValue={read('port',0)} required disabled={busy}/></label>
      </> : <label>{t('Service parameters')}<input name="value" maxLength={4096} defaultValue={read('value')} placeholder={'alpn="h3,h2"'} disabled={busy}/></label>}
    </div>}
    <label>{t('DNS comment (optional)')}<input name="comment" maxLength={500} defaultValue={row?.comment ?? ''} disabled={busy}/></label>
    <label>{t('DNS tags (name:value, one per line)')}<textarea name="tags" rows={3} maxLength={1010} defaultValue={row?.tags?.join('\n') ?? ''} disabled={busy}/></label>
    <label>{t('TTL in seconds (1 for Auto)')}<input name="ttl" type="number" min={1} max={86400} defaultValue={row?.ttl ?? 1} disabled={busy || isProxied} required/></label>
    {type === 'MX' && <label>{t('MX priority')}<input name="priority" type="number" min={0} max={65535} defaultValue={row?.priority ?? 10} required disabled={busy}/></label>}
    {canProxy(type) && row?.proxiable !== false && <label className="inline-label"><input type="checkbox" checked={proxied} disabled={busy} onChange={event => setProxied(event.target.checked)}/>{t('Proxied')}</label>}
    <Button variant="default" type="submit" disabled={busy}>{t(busy ? 'Saving…' : 'Save record')}</Button>
  </form>
}
