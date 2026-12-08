import { useEffect, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { fuzzy } from '../../demo/scenario'
import { dnsApi, recordTypes, type DnsFilter, type DnsRow, type DnsSearchResult, type DomainTarget, type ListPage } from '../../model/dns'
import { cloudflareCredential, errorText, type Profile } from '../../model/live'
import type { Zone } from '../../model/types'
import { DnsPanel } from './DnsPanel'
import { DomainSsl, RegistrarPanel } from './DomainAssets'
import { RedirectPanel } from './RedirectPanel'
import { DnsUtilities } from './DnsUtilities'
import { DnsImport } from './DnsImport'

type Load<T> = { key: string; data: ListPage<T> } | { key: string; error: string }

export function LiveDomains({ profile, onSettings, target }: {profile: Profile; onSettings: () => void; target?: DomainTarget}) {
  const { t } = useLanguage()
  const [zone, setZone] = useState<Zone | undefined>(target?.zone)
  const [sslZone, setSslZone] = useState<Zone>()
  const [record, setRecord] = useState(target?.recordId ?? undefined)
  const [page, setPage] = useState(1)
  const [load, setLoad] = useState<Load<Zone>>()
  const [retry, setRetry] = useState(0)
  const [view, setView] = useState<'dns' | 'ssl' | 'registrar' | 'redirects'>('dns')
  const [filter, setFilter] = useState('')
  const credential = cloudflareCredential(profile, view === 'dns' || view === 'ssl' ? 'domains' : view)
  const key = `${profile.id}:${credential?.resource}:${page}:${retry}`
  const zones = load?.key === key ? load : undefined
  const zonePage = zones && 'data' in zones ? zones.data : undefined
  const scope = view === 'ssl' ? sslZone : zone
  const selected = view === 'ssl' ? sslZone ?? zonePage?.items[0] : zone

  useEffect(() => {
    if (!credential || (view === 'registrar' || view === 'redirects')) return
    let active = true
    void dnsApi.zones(profile.id, page).then(
      data => { if (active) setLoad({key, data}) },
      problem => { if (active) setLoad({key, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [profile.id, credential, key, page, view])

  const filtered = (scope && !zonePage?.items.some(item => item.id === scope.id) ? [scope, ...(zonePage?.items ?? [])] : zonePage?.items ?? [])
    .filter(item => view === 'dns' || fuzzy(filter, item.name))
  return <div className="stack">
    <nav className="actions domain-views" aria-label={t('Domain views')}>
      <Button onClick={() => {setView('dns');setPage(1)}} aria-pressed={view === 'dns'}>{t('DNS records')}</Button>
      <Button onClick={() => {setView('ssl');setPage(1)}} aria-pressed={view === 'ssl'}>{t('SSL certificates')}</Button>
      <Button onClick={() => setView('registrar')} aria-pressed={view === 'registrar'}>Registrar</Button>
      <Button onClick={() => setView('redirects')} aria-pressed={view === 'redirects'}>{t('Bulk Redirects')}</Button>
    </nav>
    {!credential && <section className="panel"><p>{t('Connect a Cloudflare credential in settings.')}</p><Button onClick={onSettings}>{t('Profile settings')}</Button></section>}
    {credential && (view === 'dns' || view === 'ssl') && <section className="panel">
      <div className="panel-head"><h2>{t('Cloudflare zones')}</h2><Button onClick={() => setRetry(value => value + 1)}>{t('Refresh')}</Button></div>
      {!zones && <p className="muted" aria-busy="true">{t('Loading zones…')}</p>}
      {zones && 'error' in zones && <p className="notice" role="alert">{t(zones.error)}</p>}
      {(view === 'dns' || zonePage) && <div className="actions">
          {view === 'ssl' && <label className="inline-label">{t('Filter loaded zones')}<input type="search" value={filter} onChange={event => setFilter(event.target.value)}/></label>}
          {(view === 'dns' || filtered.length > 0) && <label className="inline-label">{t('Zone')}<select value={selected?.id ?? ''} onChange={event => {
            const next = filtered.find(item => item.id === event.target.value)
            if (view === 'ssl') setSslZone(next)
            else {setRecord(undefined);setZone(next)}
          }}>
            {view === 'dns' && <option value="">{t('All zones')}</option>}
            {view === 'ssl' && !filtered.some(item => item.id === selected?.id) && <option value="">{t('Select a zone')}</option>}
            {filtered.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
          </select></label>}
        </div>}
      {zonePage && <>
        {!filtered.length && <p className="muted">{t(view === 'ssl' && filter.trim() ? 'No matching zones.' : 'No domains in this account. Check the account ID and the token’s zone access.')}</p>}
        <Pagination page={page} data={zonePage} move={next => { if (view === 'ssl') setSslZone(undefined); setPage(next) }}/>
      </>}
    </section>}
    {credential && view === 'dns' && (zone
      ? <Records key={zone.id} profileId={profile.id} zone={zone} writes={credential.allowWrites} recordId={record} endSearch={() => setRecord(undefined)} onSettings={onSettings}/>
      : <AllZoneRecords profileId={profile.id} writes={credential.allowWrites} onSettings={onSettings}/>)}
    {credential && view === 'ssl' && selected && zonePage && <DomainSsl key={JSON.stringify([profile.id,selected.id])} profileId={profile.id} zone={selected} writes={credential.allowWrites}/>}
    {credential && view === 'registrar' && <RegistrarPanel profileId={profile.id}/>}
    {credential && view === 'redirects' && <RedirectPanel profileId={profile.id} writes={credential.allowWrites}/>}
  </div>
}

const filterTypes = [...new Set([...recordTypes,'CERT','DNSKEY','DS','LOC','NAPTR','NS','OPENPGPKEY','PTR','SMIMEA','SSHFP','TLSA','URI'])].sort()

function RecordFilters({ allZones = false, busy = false, onSearch }: { allZones?: boolean; busy?: boolean; onSearch: (filter: DnsFilter) => void }) {
  const { t } = useLanguage()
  return <form className="actions dns-filters" onSubmit={event => {
    event.preventDefault()
    if (busy) return
    const form = new FormData(event.currentTarget)
    const name = String(form.get('name')).trim()
    const proxy = String(form.get('proxy'))
    if (allZones && !name) return
    onSearch({search:name,type:String(form.get('type')),proxied:proxy ? proxy === 'yes' : undefined})
  }}>
    <label>{t('DNS name contains')}<input name="name" type="search" maxLength={253} required={allZones} placeholder={allZones ? 'blog' : undefined}/></label>
    <label>{t('Type')}<select name="type">
      <option value="">{t('All types')}</option>
      {filterTypes.map(type => <option key={type}>{type}</option>)}
    </select></label>
    <label>{t('Proxy status')}<select name="proxy"><option value="">{t('All statuses')}</option><option value="yes">{t('Proxied')}</option><option value="no">{t('DNS only')}</option></select></label>
    <Button type="submit" disabled={busy}>{t(allZones ? 'Search DNS records' : 'Filter DNS records')}</Button>
  </form>
}

type SearchResponse = { data: DnsSearchResult } | { error: string }

function AllZoneRecords({ profileId, writes, onSettings }: { profileId: string; writes: boolean; onSettings: () => void }) {
  const { t } = useLanguage()
  const [search, setSearch] = useState<{ version: number; filter: DnsFilter }>()
  const [response, setResponse] = useState<{ version: number; result: SearchResponse }>()
  const result = response?.version === search?.version ? response?.result : undefined
  const busy = Boolean(search && !result)
  const data = result && 'data' in result ? result.data : undefined
  const incomplete = data && (data.zoneListIncomplete || data.failedZones > 0)
  function submit(filter: DnsFilter) {
    setSearch(old => ({version: (old?.version ?? 0) + 1, filter}))
  }
  useEffect(() => {
    if (!search) return
    let active = true
    void dnsApi.search(profileId, search.filter).then(
      data => { if (active) setResponse({version: search.version, result: {data}}) },
      problem => { if (active) setResponse({version: search.version, result: {error:errorText(problem)}}) },
    )
    return () => { active = false }
  }, [profileId, search])

  return <>
    <section className="panel" aria-busy={busy}>
      <div className="panel-head"><h2>{t('Search DNS records')}</h2></div>
      <p className="muted">{t('Search by part of a record name across every zone this account can access. Choose a zone to browse or add records.')}</p>
      <RecordFilters allZones busy={busy} onSearch={submit}/>
      {busy && <p className="muted" role="status">{t('Searching all zones…')}</p>}
      {result && 'error' in result && <p className="notice" role="alert">{t(result.error)}</p>}
      {incomplete && <p className="notice" role="alert">{t('Some zones could not be searched. Results may be incomplete.')}</p>}
      {search && (incomplete || (result && 'error' in result)) && <Button onClick={() => submit(search.filter)}>{t('Retry')}</Button>}
      {data && <p className="muted" role="status">{t('Zones searched: {searched} · Zones with matches: {matches}', {searched: data.zonesSearched, matches: data.groups.length})}</p>}
      {data?.groups.length === 0 && !incomplete && <p className="muted">{t('No matching DNS records.')}</p>}
      {Boolean(data?.groups.length) && !writes && <div className="actions domain-write-help"><p className="muted">{t('To edit records, use a token with DNS Write and allow changes in Settings.')}</p><Button variant="ghost" onClick={onSettings}>{t('Profile settings')}</Button></div>}
    </section>
    {search && data?.groups.map(group => <Records key={JSON.stringify([search.version,group.zone.id])} profileId={profileId} zone={group.zone} writes={writes}
      onSettings={onSettings} searchGroup={{filter: search.filter, initial: group.records}}/>)}
  </>
}

function Records({ profileId, zone, writes, recordId, endSearch, onSettings, searchGroup }: {
  profileId: string; zone: Zone; writes: boolean; recordId?: string; endSearch?: () => void; onSettings: () => void
  searchGroup?: { filter: DnsFilter; initial: ListPage<DnsRow> }
}) {
  const { t } = useLanguage()
  const [page, setPage] = useState(1)
  const [localFilter,setFilter] = useState<DnsFilter>({})
  const [retry, setRetry] = useState(0)
  const [load, setLoad] = useState<Load<DnsRow>>()
  const filter = searchGroup?.filter ?? localFilter
  const initial = retry === 0 && page === 1 ? searchGroup?.initial : undefined
  const key = JSON.stringify([profileId,zone.id,recordId ?? page,retry,filter])
  const result = initial ? {key, data:initial} : load?.key === key ? load : undefined
  const records = result && 'data' in result ? result.data : undefined
  useEffect(() => {
    if (initial) return
    let active = true
    const request = recordId ? dnsApi.record(profileId, zone.id, recordId).then(row => ({items:[row], totalPages:1})) : dnsApi.records(profileId, zone.id, page, filter)
    void request.then(
      data => { if (active) setLoad({key, data}) },
      problem => { if (active) setLoad({key, error:errorText(problem)}) },
    )
    return () => { active = false }
  }, [filter, initial, key, page, profileId, recordId, zone.id])

  return <>
    {!recordId && !searchGroup && <RecordFilters onSearch={next => {setPage(1);setFilter(next);setRetry(value => value + 1)}}/>}

    {!result && <section className="panel" aria-busy="true">{t('Loading records…')}</section>}
    {result && 'error' in result && <section className="panel"><p className="notice" role="alert">{t(result.error)}</p><Button onClick={() => setRetry(value => value + 1)}>{t('Retry')}</Button>{recordId && <Button onClick={endSearch}>{t('Show all records')}</Button>}</section>}
    {records && <>
      <DnsPanel zone={zone} rows={records.items} writes={writes} searchGroup={Boolean(searchGroup)} endSearch={recordId ? endSearch : undefined} onSettings={onSettings} change={async change => {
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
    {!recordId && !searchGroup && writes && <DnsImport key={zone.id} id={profileId} zone={zone.id} onUpdated={()=>setRetry(value=>value+1)}/>}
    {!recordId && !searchGroup && <DnsUtilities key={JSON.stringify([page,filter])} id={profileId} zone={zone} rows={records?.items??[]} canWrite={writes}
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
