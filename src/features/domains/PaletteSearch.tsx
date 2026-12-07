import { useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { errorText } from '../../model/live'
import { searchDomains, type DomainHit, type DomainSearchResult, type TunnelHit } from '../../model/dns'

type Result = { key: string; data: DomainSearchResult | string }

export function PaletteSearch({query, jump, jumpTunnel}: {query: string; jump: (hit: DomainHit) => void; jumpTunnel:(hit:TunnelHit)=>void}) {
  const {t} = useLanguage()
  const input = query.trim().toLowerCase()
  const [tunnels,setTunnels]=useState(true)
  const [records, setRecords] = useState(true)
  const [result, setResult] = useState<Result>()
  const [busy, setBusy] = useState(false)
  const key = JSON.stringify([input, records, tunnels])
  const data = result?.key === key ? result.data : undefined
  async function search() {
    if (busy || input.length < 3) return
    setBusy(true); setResult(undefined)
    try { setResult({key,data:await searchDomains(input, records, tunnels)}) }
    catch (error) {setResult({key,data:errorText(error)})}
    finally {setBusy(false)}
  }
  if (input.length < 3) return null
  return <div className="palette-network">
    <form id="palette-network-search" className="actions" onSubmit={event => {event.preventDefault();void search()}}>
      <label className="inline-label"><input type="checkbox" checked={records} disabled={busy} onChange={event => setRecords(event.target.checked)}/>{t('Include DNS records')}</label>
      <label className="inline-label"><input type="checkbox" checked={tunnels} disabled={busy} onChange={event=>setTunnels(event.target.checked)}/>{t('Include tunnels')}</label>
      <Button type="submit" disabled={busy}>{t(busy ? 'Searching accounts…' : 'Search connected accounts')}</Button>
    </form>
    {typeof data === 'string' && <p className="notice" role="alert">{t(data)}</p>}
    {typeof data === 'object' && <>
      <p role="status" className="muted">{t('Searched {profiles} profiles and DNS in {zones} zones.', {profiles:data.profiles,zones:data.recordZones})}
        {' '}{data.partial || data.failed ? t('Results may be incomplete.') : ''}</p>
      {data.failed > 0 && <p className="muted">{t('{count} requests failed.', {count:data.failed})}</p>}
      {tunnels&&<p className="muted">{t('Checked tunnels in {profiles} profiles and {configs} remote ingress configurations.',{profiles:data.tunnelProfiles,configs:data.tunnelIngress})}
        {' '}{t('Use a dot in the query to include remote tunnel hostnames.')}</p>}
      {data.hits.length === 0 && data.tunnelHits.length===0 && <p className="muted">{t('No matching resources were returned.')}</p>}
      {data.hits.map(hit => <button type="button" data-command-result key={`${hit.profileId}:${hit.zone.id}:${hit.recordId ?? ''}`} onClick={() => jump(hit)}>
        <span>{hit.name}</span><small>{hit.recordType ? hit.recordType + ' · ' : ''}{hit.profileName}</small></button>)}
      {data.tunnelHits.map(hit=><button type="button" data-command-result key={[(hit.hostname??''),hit.profileId,hit.tunnelId].join(':')} onClick={()=>jumpTunnel(hit)}>
        <span>{hit.hostname??hit.tunnelName}</span><small>Cloudflare Tunnel · {hit.hostname?hit.tunnelName+' · ':''}{hit.profileName}</small></button>)}
    </>}
  </div>
}
