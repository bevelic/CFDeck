import { useState } from 'react'
import { Cloud, KeyRound } from 'lucide-react'
import { Button } from '../../components/ui/button'
import { useLanguage } from '../../components/Language'
import { cloudflareProducts, live, type CloudflareProduct, type Profile, type ScopedToken } from '../../model/live'

const products = Object.keys(cloudflareProducts) as CloudflareProduct[]
type Editor = { kind: 'default' | 'r2' | 'dedicated'; token?: ScopedToken }

export function CloudflareSettings({ profile, busy, run, onChange }: {
  profile: Profile; busy: boolean; run: (action: () => Promise<void>) => Promise<void>; onChange: (profile: Profile) => void
}) {
  const { t } = useLanguage()
  const [editor, setEditor] = useState<Editor>()
  const [remove, setRemove] = useState<Editor>()
  const defaultToken = profile.credentials.find(item => item.provider === 'cloudflare')
  const r2 = profile.credentials.find(item => item.provider === 'r2')
  const tokens = profile.cloudflareTokens ?? []
  const account = defaultToken?.resource ?? tokens[0]?.resource ?? r2?.resource
  const r2Mismatch = !!r2 && account?.toLowerCase() !== r2.resource.toLowerCase()
  const tokenName = (entry: Editor) => entry.token?.label ?? t(entry.kind === 'r2' ? 'R2 object access (S3)' : 'Default API token')

  function save(form: HTMLFormElement, entry: Editor) {
    const values = new FormData(form)
    const accountId = account ?? String(values.get('account') ?? '').trim().toLowerCase()
    const secret = String(values.get('secret') ?? '').trim()
    const allowWrites = values.has('writes')
    void run(async () => {
      const next = entry.kind === 'dedicated'
        ? await live.scopedToken(profile.id, {
          operation: 'save', tokenId: entry.token?.id, accountId, secret, allowWrites,
          label: String(values.get('label') ?? ''),
          products: values.getAll('product') as CloudflareProduct[],
        })
        : await live.credential(profile.id, entry.kind === 'r2' ? 'r2' : 'cloudflare', {
          secret, resource: accountId, allowWrites,
          keyId: String(values.get('key-id') ?? '').trim() || undefined,
          bucket: String(values.get('bucket') ?? '').trim() || undefined,
          origin: String(values.get('origin') ?? '').trim() || undefined,
        })
      form.reset()
      onChange(next)
      setEditor(undefined)
    })
  }

  return <section className="panel stack credential-panel">
    <div className="panel-head"><h2><Cloud size={18} aria-hidden="true"/> Cloudflare</h2></div>
    {account && <p className="muted account-id">{t('Cloudflare account ID')} <code>{account}</code></p>}
    <p className="muted">{t('One account ID for all its Cloudflare features. Add another profile for a different account.')}</p>
    <div className="credential-group">
      <h3>{t('Cloudflare API tokens')}</h3>
      <p className="muted">{t('Use one default token across products, or assign named tokens to selected features. Cloudflare controls what each token can access.')}</p>
      {defaultToken && <div className="record credential-row">
        <KeyRound size={16} aria-hidden="true"/>
        <span className="record-name"><strong>{t('Default API token')}</strong><small>{t('Used for features without a dedicated token')}</small></span>
        <label className="inline-label"><input type="checkbox" checked={defaultToken.allowWrites} disabled={busy}
          onChange={event => { const enabled = event.target.checked; void run(async () => onChange(await live.setCloudflareWrites(profile.id, enabled))) }}/>{t('Allow changes after confirmation')}</label>
        <Button disabled={busy} onClick={() => { setRemove(undefined); setEditor({ kind: 'default' }) }}>{t('Replace token')}</Button>
        <Button disabled={busy} onClick={() => { setEditor(undefined); setRemove({ kind: 'default' }) }}>{t('Disconnect')}</Button>
      </div>}
      {[...tokens].sort((a,b) => a.label.localeCompare(b.label)).map(token => <div className="record credential-row" key={token.id}>
        <KeyRound size={16} aria-hidden="true"/>
        <span className="record-name"><strong>{token.label}</strong><small>{token.products.map(product => t(cloudflareProducts[product])).join(' · ')}</small></span>
        <span className="tag">{t(token.allowWrites ? 'Writes enabled' : 'Read only in CFDeck')}</span>
        <Button disabled={busy} onClick={() => { setRemove(undefined); setEditor({ kind: 'dedicated', token }) }}>{t('Edit')}</Button>
        <Button disabled={busy} onClick={() => { setEditor(undefined); setRemove({ kind: 'dedicated', token }) }}>{t('Disconnect')}</Button>
      </div>)}
      <div className="actions">
        {!defaultToken && <Button disabled={busy} variant="default" onClick={() => { setRemove(undefined); setEditor({ kind: 'default' }) }}>{t('Add default token')}</Button>}
        <Button disabled={busy} onClick={() => { setRemove(undefined); setEditor({ kind: 'dedicated' }) }}>{t('Add dedicated token')}</Button>
      </div>
    </div>
    <div className="credential-group">
      <h3>{t('R2 object access (S3)')}</h3>
      <p className="muted">{t('The Cloudflare API token manages buckets. To browse or upload objects, add the R2 Access Key ID and Secret Access Key.')}</p>
      {r2Mismatch && <p className="notice" role="status">{t('The saved R2 key uses a different account. Reconnect it here with keys for this account, or add a separate profile.')}</p>}
      {r2 ? <div className="record credential-row">
        <KeyRound size={16} aria-hidden="true"/>
        <span className="record-name"><strong>{r2.bucket || t('Configured')}</strong><small>{t(r2.allowWrites ? 'Writes enabled' : 'Read only in CFDeck')}</small></span>
        <Button disabled={busy} onClick={() => { setRemove(undefined); setEditor({ kind: 'r2' }) }}>{t('Replace S3 keys')}</Button>
        <Button disabled={busy} onClick={() => { setEditor(undefined); setRemove({ kind: 'r2' }) }}>{t('Disconnect')}</Button>
      </div> : <div><Button disabled={busy} onClick={() => { setRemove(undefined); setEditor({ kind: 'r2' }) }}>{t('Add S3 keys')}</Button></div>}
    </div>
    {remove && <div className="notice" role="group" aria-label={t('Confirm removal')}>
      <p>{t('Remove {name} from this device?', {name: tokenName(remove)})}</p>
      {remove.kind === 'dedicated' && <p>{t('Its features will use the default token if one is saved.')}</p>}
      <div className="actions"><Button variant="danger" disabled={busy} onClick={() => {
        void run(async () => {
          const next = remove.token
            ? await live.scopedToken(profile.id, { operation: 'remove', tokenId: remove.token.id })
            : await live.credential(profile.id, remove.kind === 'r2' ? 'r2' : 'cloudflare', null)
          onChange(next); setRemove(undefined)
        })
      }}>{t('Confirm removal')}</Button><Button disabled={busy} onClick={() => setRemove(undefined)}>{t('Cancel')}</Button></div>
    </div>}
    {editor && <div className="credential-group" key={editor.token?.id ?? editor.kind}>
      <h3>{editor.kind === 'default' ? t(defaultToken ? 'Replace token' : 'Add default token')
        : editor.kind === 'r2' ? t(r2 ? 'Replace S3 keys' : 'Add S3 keys')
        : t(editor.token ? 'Edit dedicated token' : 'Add dedicated token')}</h3>
      <form className="settings-form" onSubmit={event => { event.preventDefault(); if (!busy) save(event.currentTarget, editor) }}>
        {!account && <label>{t('Cloudflare account ID')}<input name="account" required pattern="[0-9a-fA-F]{32}" maxLength={32} autoComplete="off" spellCheck={false} disabled={busy}/></label>}
        {editor.kind === 'dedicated' && <label>{t('Token name')}<input name="label" required maxLength={80} defaultValue={editor.token?.label} disabled={busy} placeholder={t('e.g. Network operations')}/></label>}
        {editor.kind === 'r2' && <>
          <label>{t('Access key ID')}<input name="key-id" required autoComplete="off" maxLength={128} disabled={busy}/></label>
          <label>{t('Default bucket (optional)')}<input name="bucket" maxLength={63} autoComplete="off" defaultValue={r2?.bucket} disabled={busy}/></label>
          <label>{t('Public HTTPS origin (optional)')}<input name="origin" type="url" placeholder="https://assets.example" defaultValue={r2?.origin} disabled={busy}/></label>
        </>}
        <label>{t(editor.kind === 'r2' ? 'Secret access key' : editor.token ? 'New API token (leave blank to keep current)' : 'Cloudflare API token')}
          <input name="secret" type="password" required={!editor.token} maxLength={4096} autoComplete="off" disabled={busy}/></label>
        {editor.kind === 'dedicated' && <fieldset className="credential-products" disabled={busy}>
          <legend>{t('Features that use this token')}</legend>
          <p className="muted">{t('Selected features use only this token. Unassigned features use the default token if available. Cloudflare permissions stay the same.')}</p>
          <div className="credential-products-grid">{products.map(product => {
            const assigned = tokens.find(token => token.id !== editor.token?.id && token.products.includes(product))
            return <label className="inline-label" key={product}><input type="checkbox" name="product" value={product}
              disabled={!!assigned} defaultChecked={editor.token?.products.includes(product)}/>
              <span>{t(cloudflareProducts[product])}{assigned && <small>{t('Assigned to {name}', {name: assigned.label})}</small>}</span>
            </label>
          })}</div>
        </fieldset>}
        <label className="inline-label"><input name="writes" type="checkbox" disabled={busy} defaultChecked={
          editor.kind === 'r2' ? r2?.allowWrites : editor.kind === 'default' ? defaultToken?.allowWrites : editor.token?.allowWrites
        }/>{t('Allow changes after confirmation')}</label>
        <div className="actions"><Button type="submit" variant="default" disabled={busy}>{t('Save credential')}</Button>
          <Button disabled={busy} onClick={() => setEditor(undefined)}>{t('Cancel')}</Button></div>
      </form>
    </div>}
  </section>
}
