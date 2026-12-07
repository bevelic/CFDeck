import { useCallback, useState } from 'react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import type { ListPage } from '../../model/dns'
import { errorText } from '../../model/live'
import { servingOrigin, type R2Domain, type R2DomainChange } from '../../model/storage'
import type { Zone } from '../../model/types'
import { useProviderQuery } from '../../model/useProviderQuery'

type Props = {
  bucket: string; matching: boolean; canWrite: boolean; busy: boolean; demo?: boolean
  fetchZones: (page: number) => Promise<ListPage<Zone>>; changeDomain: (draft: R2DomainChange) => Promise<void>
  selected: string; select: (domain: string) => void
  result?: R2Domain[] | string; refresh: () => void
}

const states = new Set(['active', 'pending', 'initializing', 'deactivated', 'blocked', 'error', 'unknown'])

export function R2Domains({bucket, matching, canWrite, busy, demo, fetchZones, changeDomain, selected, select, result, refresh}: Props) {
  const {t} = useLanguage()
  const [open, setOpen] = useState(false)
  const [page, setPage] = useState(1)
  const [draft, setDraft] = useState<R2DomainChange>()
  const [working, setWorking] = useState(false)
  const [message, setMessage] = useState<{text: string; error?: boolean}>()
  const loadZones = useCallback(() => fetchZones(page), [page, fetchZones])
  const zones = useProviderQuery(matching && open && canWrite ? loadZones : undefined)
  const zonePage = typeof zones.data === 'object' ? zones.data : undefined
  const domains = Array.isArray(result) ? result : []
  const statusText = (state: string) => states.has(state) ? t('R2 domain status: ' + state) : t('Unknown')
  const ready = domains.filter(domain => servingOrigin(domain))
  const frozen = busy || working

  async function confirm() {
    if (!draft || frozen) return
    setWorking(true); setMessage(undefined)
    try {
      await changeDomain(draft)
      if ((draft.operation === 'detach' || (draft.operation === 'access' && !draft.enabled)) && selected === draft.domain) select('')
      setMessage({text:draft.operation === 'detach' ? 'Custom domain detached.' : demo ? 'Sample domain updated.' : 'Custom domain settings updated. Ownership and TLS can take time to activate.'})
    } catch (problem) {
      setMessage({text:errorText(problem), error:true})
    } finally {setWorking(false); setDraft(undefined); refresh()}
  }

  return <details onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>{t('R2 custom domains')}{ready.length ? ' · ' + ready.length : ''}</summary>
    <div className="panel-head">
      <p className="muted">{t('Custom domains serve objects from this bucket over public HTTPS.')}</p>
      {matching && !demo && <Button disabled={frozen} onClick={refresh}>{t('Refresh')}</Button>}
    </div>
    {!matching ? <p>{t('R2 and Cloudflare must use the same account for custom domains.')}</p>
      : result === undefined ? <p aria-busy="true">{t('Loading custom domains…')}</p>
      : typeof result === 'string' ? <p className="notice" role="alert">{t(result)}</p>
      : domains.length === 0 ? <p>{t('No custom domains are attached to this bucket.')}</p>
      : <>
        <label className="inline-label">{t('Domain for copied links')}
          <select disabled={frozen} value={selected} onChange={event => select(event.target.value)}>
            <option value="">{t(demo ? 'Use the first active demo domain' : 'Use the configured origin, if any')}</option>
            {selected && !ready.some(item => item.domain === selected) && <option value={selected} disabled>{selected}</option>}
            {ready.map(domain => <option key={domain.domain} value={domain.domain}>{domain.domain}</option>)}
          </select>
        </label>
        {domains.map(domain => <div className="record" key={domain.domain}>
          <span className="record-name"><strong>{domain.domain}</strong><small>{t('Access: {access} · Ownership: {ownership} · TLS: {tls}', {
            access:t(domain.enabled ? 'Enabled' : 'Disabled'), ownership:statusText(domain.status.ownership),
            tls:statusText(domain.status.ssl),
          })}</small></span>
          {canWrite && <Button disabled={frozen || !!draft} onClick={() => {setMessage(undefined); setDraft({operation:'access', domain:domain.domain, previous:domain.enabled, enabled:!domain.enabled})}}>
            {t(domain.enabled ? 'Disable public access' : 'Enable public access')}
          </Button>}
          {canWrite && <Button variant="danger" disabled={frozen || !!draft} onClick={() => {setMessage(undefined); setDraft({operation:'detach',domain:domain.domain,previous:domain.enabled})}}>{t('Detach custom domain')}</Button>}
        </div>)}
      </>}
    {matching && open && canWrite && Array.isArray(result) && <>
      {typeof zones.data === 'string' && <p className="notice" role="alert">{t(zones.data)} <Button onClick={zones.refresh}>{t('Retry')}</Button></p>}
      {zones.data === undefined && <p aria-busy="true">{t('Loading zones…')}</p>}
      {zonePage?.items.length ? <form className="actions" onSubmit={event => {
        event.preventDefault()
        const value = new FormData(event.currentTarget)
        setMessage(undefined)
        setDraft({operation:'attach', zone:String(value.get('zone')), domain:String(value.get('domain')).trim().toLowerCase()})
      }}>
        <label>{t('Cloudflare zone')}<select name="zone" required disabled={frozen || !!draft}>{zonePage.items.map(zone => <option key={zone.id} value={zone.id}>{zone.name}</option>)}</select></label>
        <label>{t('Public hostname')}<input name="domain" placeholder="files.example.com" maxLength={253} required disabled={frozen || !!draft}/></label>
        <Button type="submit" disabled={frozen || !!draft}>{t('Review domain binding')}</Button>
      </form> : zonePage && <p>{t('No zones returned.')}</p>}
      {(page > 1 || (zonePage?.totalPages ?? 0) > page) && <div className="actions list-pages">
        <Button disabled={frozen || !!draft || page <= 1} onClick={() => setPage(page-1)}>{t('Previous')}</Button>
        <span>{t('Page {page}', {page})}</span><Button disabled={frozen || !!draft || (zonePage?.totalPages ?? 0) <= page} onClick={() => setPage(page+1)}>{t('Next')}</Button>
      </div>}
    </>}
    {draft && <div className="notice">
      <p>{t(draft.operation === 'detach' ? 'Detach {domain} from {bucket}? Links at this hostname may stop working. Objects remain in the bucket.' : draft.operation === 'access' && !draft.enabled ? 'Disable public access to {bucket} at {domain}?' : 'Make existing and future objects in {bucket} publicly accessible at {domain}?', {bucket,domain:draft.domain})}</p>
      <Button variant="danger" disabled={frozen} onClick={() => void confirm()}>{t('Confirm')}</Button>
      <Button disabled={working} onClick={() => setDraft(undefined)}>{t('Cancel')}</Button>
    </div>}
    {message && <p className="notice" role={message.error ? 'alert' : 'status'}>{t(message.text)}</p>}
  </details>
}
