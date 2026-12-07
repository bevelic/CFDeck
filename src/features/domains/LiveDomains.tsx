import { useEffect, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { fuzzy } from '../../demo/scenario'
import { dnsApi, recordTypes, type DnsFilter, type DnsRow, type DomainTarget, type ListPage } from '../../model/dns'
import { errorText, type Profile } from '../../model/live'
import type { Zone } from '../../model/types'
import { DnsPanel } from './DnsPanel'
import { DomainSsl, RegistrarPanel } from './DomainAssets'
import { RedirectPanel } from './RedirectPanel'
import { DnsUtilities } from './DnsUtilities'
import { DnsImport } from './DnsImport'

type Load<T> = { key: string; data: ListPage<T> } | { key: string; error: string }

export function LiveDomains({ profile, onSettings, target }: {profile: Profile; onSettings: () => void; target?: DomainTarget}) {
  const { t } = useLanguage()
  const credential = profile.credentials.find(item => item.provider === 'cloudflare')
  const [zone, setZone] = useState<Zone | undefined>(target?.zone)
  const [record, setRecord] = useState(target?.recordId ?? undefined)
  const [page, setPage] = useState(1)
  const [load, setLoad] = useState<Load<Zone>>()
  const [retry, setRetry] = useState(0)
  const [view, setView] = useState<'dns' | 'ssl' | 'registrar' | 'redirects'>('dns')
  const [filter, setFilter] = useState('')
  const key = `${profile.id}:${credential?.resource}:${page}:${retry}`
  const zones = load?.key === key ? load : undefined
  const zonePage = zones && 'data' in zones ? zones.data : undefined
  const selected = zone ?? zonePage?.items[0]

  useEffect(() => {
    if (!credential || (view === 'registrar' || view === 'redirects')) return
    let active = true
    void dnsApi.zones(profile.id, page).then(
      data => { if (active) setLoad({key, data}) },
      problem => { if (active) setLoad({key, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [profile.id, credential, key, page, view])

  if (!credential) return <section className="panel"><p>{t('Connect a Cloudflare credential in settings.')}</p><Button onClick={onSettings}>{t('Profile settings')}</Button></section>
  const filtered = (zone && !zonePage?.items.some(item => item.id === zone.id) ? [zone, ...(zonePage?.items ?? [])] : zonePage?.items ?? [])
    .filter(item => fuzzy(filter, item.name))
  return <div className="stack">
    <nav className="actions domain-views" aria-label={t('Domain views')}>
      <Button onClick={() => setView('dns')} aria-pressed={view === 'dns'}>{t('DNS records')}</Button>
      <Button onClick={() => setView('ssl')} aria-pressed={view === 'ssl'}>{t('SSL certificates')}</Button>
      <Button onClick={() => setView('registrar')} aria-pressed={view === 'registrar'}>Registrar</Button>
      <Button onClick={() => setView('redirects')} aria-pressed={view === 'redirects'}>{t('Bulk Redirects')}</Button>
    </nav>
    {(view === 'dns' || view === 'ssl') && <section className="panel">
      <div className="panel-head"><h2>{t('Cloudflare zones')}</h2><Button onClick={() => setRetry(value => value + 1)}>{t('Refresh')}</Button></div>
      {!zones && <p className="muted" aria-busy="true">{t('Loading zones…')}</p>}
      {zones && 'error' in zones && <p className="notice" role="alert">{t(zones.error)}</p>}
      {zonePage && <>
        <div className="actions">
          <label className="inline-label">{t('Filter loaded zones')}<input type="search" value={filter} onChange={event => setFilter(event.target.value)}/></label>
          {filtered.length > 0 && <label className="inline-label">{t('Zone')}<select value={selected?.id ?? ''} onChange={event => {setRecord(undefined);setZone(filtered.find(item => item.id === event.target.value))}}>
            {!filtered.some(item => item.id === selected?.id) && <option value="">{t('Select a zone')}</option>}
            {filtered.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
          </select></label>}
        </div>
        {!filtered.length && <p className="muted">{t(filter.trim() ? 'No matching zones.' : 'No domains in this account. Check the account ID and the token’s zone access.')}</p>}
        <Pagination page={page} data={zonePage} move={next => { setRecord(undefined); setZone(undefined); setPage(next) }}/>
      </>}
    </section>}
    {view === 'dns' && selected && (zonePage || !!zone) && <Records key={selected.id} profileId={profile.id} zone={selected} writes={credential.allowWrites} recordId={record} endSearch={() => setRecord(undefined)} onSettings={onSettings}/>}
    {view === 'ssl' && selected && zonePage && <DomainSsl key={JSON.stringify([profile.id,selected.id])} profileId={profile.id} zone={selected} writes={credential.allowWrites}/>}
    {view === 'registrar' && <RegistrarPanel profileId={profile.id}/>}
    {view === 'redirects' && <RedirectPanel profileId={profile.id} writes={credential.allowWrites}/>}
  </div>
}

function Records({ profileId, zone, writes, recordId, endSearch, onSettings }: { profileId: string; zone: Zone; writes: boolean; recordId?: string; endSearch: () => void; onSettings: () => void }) {
  const { t } = useLanguage()
  const [page, setPage] = useState(1)
  const [filter,setFilter] = useState<DnsFilter>({})
  const [retry, setRetry] = useState(0)
  const [load, setLoad] = useState<Load<DnsRow>>()
  const key = JSON.stringify([profileId,zone.id,recordId ?? page,retry,filter])
  const result = load?.key === key ? load : undefined
  const records = result && 'data' in result ? result.data : undefined
  useEffect(() => {
    let active = true
    const request = recordId ? dnsApi.record(profileId, zone.id, recordId).then(row => ({items:[row], totalPages:1})) : dnsApi.records(profileId, zone.id, page, filter)
    void request.then(
      data => { if (active) setLoad({key, data}) },
      problem => { if (active) setLoad({key, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [filter, key, page, profileId, recordId, zone.id])

  return <>
    {!recordId && <form className="actions dns-filters" onSubmit={event=>{
      event.preventDefault()
      const form = new FormData(event.currentTarget)
      const proxy = String(form.get('proxy'))
      setPage(1);setFilter({search:String(form.get('name')).trim(),type:String(form.get('type')),proxied:proxy ? proxy === 'yes' : undefined})
    }}>
      <label>{t('DNS name contains')}<input name="name" type="search" maxLength={253}/></label>
      <label>{t('Type')}<select name="type">
        <option value="">{t('All types')}</option>
        {[...new Set([...recordTypes,'CERT','DNSKEY','DS','LOC','NAPTR','NS','OPENPGPKEY','PTR','SMIMEA','SSHFP','TLSA','URI'])].sort().map(type=><option key={type}>{type}</option>)}
      </select></label>
      <label>{t('Proxy status')}<select name="proxy"><option value="">{t('All statuses')}</option><option value="yes">{t('Proxied')}</option><option value="no">{t('DNS only')}</option></select></label>
      <Button type="submit">{t('Filter DNS records')}</Button>
    </form>}

    {!result && <section className="panel" aria-busy="true">{t('Loading records…')}</section>}
    {result && 'error' in result && <section className="panel"><p className="notice" role="alert">{t(result.error)}</p><Button onClick={() => setRetry(value => value + 1)}>{t('Retry')}</Button>{recordId && <Button onClick={endSearch}>{t('Show all records')}</Button>}</section>}
    {records && <>
      <DnsPanel zone={zone} rows={records.items} writes={writes} endSearch={recordId ? endSearch : undefined} onSettings={onSettings} change={async change => {
        const updated = await dnsApi.change(profileId, zone.id, change)
        if (!recordId) {
          if (change.operation === 'delete' && page > 1 && records.items.length === 1) setPage(page - 1)
          setRetry(value => value + 1)
          return
        }
        // 搜索定位仅显示当前记录，按实际写入结果更新。
        setLoad(previous => {
          if (previous?.key !== key || !('data' in previous)) return previous
          const items = previous.data.items
          const next = change.operation === 'delete' ? items.filter(item => item.id !== change.id)
            : updated ? change.operation === 'create' ? [...items, updated]
              : items.map(item => item.id === updated.id ? updated : item)
              : items
          return {key, data:{...previous.data, items:next}}
        })
      }}/>
      <div className="actions"><Pagination page={page} data={records} move={setPage}/><Button onClick={() => setRetry(value => value + 1)}>{t('Refresh')}</Button></div>
    </>}
    {!recordId && writes && <DnsImport key={zone.id} id={profileId} zone={zone.id} onUpdated={()=>setRetry(value=>value+1)}/>}
    {!recordId && <DnsUtilities key={JSON.stringify([page,filter])} id={profileId} zone={zone} rows={records?.items??[]} canWrite={writes}
      onUpdated={()=>setRetry(value=>value+1)}/>}
  </>
}

function Pagination<T>({ page, data, move }: { page: number; data: ListPage<T>; move: (page: number) => void }) {
  const { t } = useLanguage()
  const more = data.totalPages == null ? data.items.length >= 50 : page < data.totalPages
  if (page === 1 && !more) return null
  return <div className="actions list-pages">
    <Button disabled={page === 1} onClick={() => move(page - 1)}>{t('Previous')}</Button>
    <span>{t('Page {page}', {page})}</span>
    <Button disabled={!more || page >= 10000} onClick={() => move(page + 1)}>{t('Next')}</Button>
  </div>
}
