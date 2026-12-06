import { useEffect, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  Activity, ArrowDownToLine, ArrowRight, Box, Cable, ChevronRight, CircleHelp, Cloud, Command,
  Globe2, LayoutGrid, Mail, Plus, RotateCcw, Search, Settings2, Sparkles, X,
} from 'lucide-react'
import { LiveWorkspace } from './features/settings/LiveWorkspace'
import { Button } from './components/ui/button'
import { LanguageSelector, useLanguage } from './components/Language'
import { freshDemo, fuzzy, localAlias, zones } from './demo/scenario'
import { DnsPanel } from './features/domains/DnsPanel'
import { DomainSsl, RegistrarPanel } from './features/domains/DomainAssets'
import { RedirectPanel } from './features/domains/RedirectPanel'
import { freshRedirectDemo } from './model/redirects'
import { demoChange } from './model/dns'
import type { Mode, Page } from './model/types'

const navigation = [
  { page: 'overview', name: 'Overview', icon: LayoutGrid },
  { page: 'domains', name: 'Domains', icon: Globe2 },
  { page: 'network', name: 'Network', icon: Cable },
  { page: 'tools', name: 'Tools', icon: Box },
  { page: 'ai', name: 'Edge & AI', icon: Sparkles },
] as const

const headings: Record<Page, { title: string; detail: string }> = {
  overview: { title: 'Infrastructure overview', detail: 'A single view of your domains, network and edge workloads.' },
  domains: { title: 'Domains & DNS', detail: 'Explore zones and review their routing configuration.' },
  network: { title: 'Private network', detail: 'Separate reachability, connections and route approval.' },
  tools: { title: 'Tools', detail: 'Work with object storage and forwarding aliases.' },
  ai: { title: 'Edge & AI', detail: 'Follow deployed services and observe gateway traffic.' },
  settings: { title: 'Workspace settings', detail: 'Manage workspace mode, accounts and app preferences.' },
}

function Panel({ children, title, label }: React.PropsWithChildren<{ title: string; label?: string }>) {
  return <section className="panel"><div className="panel-head"><h2>{title}</h2>{label && <span className="eyebrow">{label}</span>}</div>{children}</section>
}

function App() {
  const { language, t } = useLanguage()
  const [page, setPage] = useState<Page>('overview')
  const [mode, setMode] = useState<Mode>('demo')
  const [demo, setDemo] = useState(freshDemo)
  const [redirectDemo, setRedirectDemo] = useState(freshRedirectDemo)
  const [zone, setZone] = useState(zones[0].id)
  const [domainView, setDomainView] = useState<'dns' | 'ssl' | 'registrar' | 'redirects'>('dns')
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [aliasPrefix, setAliasPrefix] = useState('shop')
  const [notice, setNotice] = useState<{ key: string; values?: Record<string, number> }>()
  const [toastId, setToastId] = useState(0)
  function notify(key: string, values?: Record<string, number>) { setNotice({ key, values }); setToastId(count => count + 1) }

  useEffect(() => {
    const openSettings = () => { setPage('settings'); setOpen(false) }
    function shortcut(event: KeyboardEvent) {
      if (event.repeat || event.isComposing || event.altKey) return
      if ((event.metaKey !== event.ctrlKey) && event.key === ',') {
        event.preventDefault()
        openSettings()
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault()
        setQuery('')
        setOpen(value => !value)
      }
    }
    window.addEventListener('keydown', shortcut)
    let disposed = false
    let unlisten: (() => void) | undefined
    if (isTauri()) void listen('cfdeck-open-settings', () => { if (!disposed) openSettings() }).then(stop => {
      if (disposed) stop()
      else unlisten = stop
    }).catch(() => { /* 窗口内快捷键仍可用。 */ })
    return () => {
      disposed = true
      unlisten?.()
      window.removeEventListener('keydown', shortcut)
    }
  }, [])
  useEffect(() => {
    if (!toastId) return
    const timer = window.setTimeout(() => setNotice(undefined), 4200)
    return () => window.clearTimeout(timer)
  }, [toastId])

  const currentZone = zones.find(item => item.id === zone) ?? zones[0]
  const records = demo.records.filter(record => record.name === currentZone.name || record.name.endsWith('.' + currentZone.name))
  const commands = [
    ...navigation.map(item => ({ title: item.name, group: 'Navigate', page: item.page })),
    { title: 'Workspace settings', group: 'Navigate', page: 'settings' as const },
    ...(mode === 'demo'
      ? zones.map(item => ({ title: item.name, group: 'Domains', page: 'domains' as const, zone: item.id }))
      : []),
  ].filter(command => fuzzy(query, command.title) || fuzzy(query, t(command.title)))
  function navigate(next: Page) { setPage(next); setOpen(false) }
  async function copy(value: string) {
    try { await navigator.clipboard.writeText(value); notify('Copied to clipboard') }
    catch { notify('Clipboard is unavailable in this window') }
  }
  function addDemoFiles(files: FileList | null) {
    if (!files?.length) return
    const entries = Array.from(files, file => ({ name: file.name, bytes: file.size }))
    setDemo(state => ({ ...state, objects: [...state.objects.filter(old => !entries.some(file => file.name === old.name)), ...entries] }))
    notify('Simulated upload · {count} file(s)', { count: entries.length })
  }

  const metrics = [
    { name: 'Next domain expiry', value: '32', unit: 'days', note: 'harbor.example', icon: Globe2, page: 'domains' },
    { name: 'Tailnet devices', value: '3', unit: '/ 4 online', note: 'Control connection', icon: Cable, page: 'network' },
    { name: 'Tunnel connections', value: '2', unit: 'active', note: '1 disconnected connector', icon: Cloud, page: 'network' },
    { name: 'Gateway cache hit', value: '72.4', unit: '%', note: 'Today · UTC', icon: Activity, page: 'ai' },
    { name: 'Tokens today', value: '84.2', unit: 'k', note: 'Input + output · UTC', icon: Sparkles, page: 'ai' },
    { name: 'R2 storage', value: '2.38', unit: 'GB', note: 'Standard storage snapshot', icon: Box, page: 'tools' },
    { name: 'Workers AI allowance', value: '8,120', unit: 'Neurons', note: 'Sample remaining today · UTC', icon: Sparkles, page: 'ai' },
  ] as const

  return <div className="app-shell">
    <aside className="sidebar">
      <button className="branding" onClick={() => navigate('overview')}><img src="/cfdeck-logo.jpeg" alt="" /><span>CFDeck<small>{t('Control panel')}</small></span></button>
      <div className="section-caption">{t('Workspace')}</div>
      <nav aria-label={t('Workspace')}>{navigation.map(({ page: key, icon: Icon, name }) =>
        <button key={key} onClick={() => navigate(key)} aria-current={page === key ? 'page' : undefined}><Icon size={17}/>{t(name)}</button>)}
      </nav>
      <div className="sidebar-end">
        <button className="settings-link" aria-keyshortcuts="Meta+, Control+," onClick={() => navigate('settings')} aria-current={page === 'settings' ? 'page' : undefined}><Settings2 size={17}/> {t('Settings')}</button>
        <div className="sidebar-status"><span className="status-dot"/>{t(mode === 'demo' ? 'Local demo workspace' : 'Live workspace')}</div>
      </div>
    </aside>
    <div className="workspace">
      <header className="topbar">
        <span className="breadcrumb">{t('Workspace')} <ChevronRight size={14}/> <strong>{t(headings[page].title)}</strong></span>
        <button className="search-trigger" onClick={() => { setQuery(''); setOpen(true) }} aria-label={t('Open command palette')}><Search size={15}/><span>{t('Find anything')}</span><kbd><Command size={10}/> K</kbd></button>
        <button className="mode-chip" onClick={() => navigate('settings')}><span className="status-dot"/>{t(mode === 'demo' ? 'Demo' : 'Live')}</button>
      </header>
      <main id="content" className="content">
        <div className="hero">
          <span className="eyebrow"><span className="accent-line"/>{t(mode === 'demo' ? 'Sample workspace' : 'Personal workspace')}</span>
          <h1>{t(headings[page].title)}</h1><p>{t(headings[page].detail)}</p>
        </div>
        {page === 'settings' && <div className="language-settings"><LanguageSelector/></div>}
        {mode === 'live' ? <LiveWorkspace page={page} onSettings={() => navigate('settings')} onDemo={() => { setMode('demo'); navigate('overview') }} /> : page === 'settings' ? <Panel title={t('Workspace mode')}>
          <p className="muted">{t('Demo actions only modify synthetic data in this window.')}</p>
          <div className="actions">
            <Button variant="default" onClick={() => { setMode('demo'); navigate('overview') }}>{t('Open Demo')}</Button>
            <Button onClick={() => { setMode('live'); navigate('settings') }}>{t('Open Live')}</Button>
            <Button onClick={() => { setDemo(freshDemo()); setRedirectDemo(freshRedirectDemo()); notify('Demo workspace reset') }}><RotateCcw size={15}/>{t('Reset Demo')}</Button>
          </div>
        </Panel> : page === 'overview' ? <>
          <div className="metrics">{metrics.map(({ name, value, unit, note, icon: Icon, page }) => <button className="metric" key={name} onClick={() => navigate(page)}>
            <span className="metric-top"><Icon size={17}/>{t(name)}<ArrowRight size={15} className="metric-arrow"/></span>
            <span className="metric-value">{value} <small>{t(unit)}</small></span>
            <span className="metric-note">{t(note)}</span>
          </button>)}</div>
          <div className="notice"><CircleHelp size={18}/><span><strong>{t('Explore without connecting an account.')}</strong> {t('The values and changes in this workspace are local examples.')}</span><Button variant="ghost" onClick={() => { setDomainView('dns'); navigate('domains') }}>{t('Try DNS')} <ArrowRight size={15}/></Button></div>
        </> : page === 'domains' ? <div className="stack">
          <nav className="actions domain-views" aria-label={t('Domain views')}>
            <Button onClick={() => setDomainView('dns')} aria-pressed={domainView === 'dns'}>{t('DNS records')}</Button>
            <Button onClick={() => setDomainView('ssl')} aria-pressed={domainView === 'ssl'}>{t('SSL certificates')}</Button>
            <Button onClick={() => setDomainView('registrar')} aria-pressed={domainView === 'registrar'}>Registrar</Button>
            <Button onClick={() => setDomainView('redirects')} aria-pressed={domainView === 'redirects'}>{t('Bulk Redirects')}</Button>
          </nav>
          {(domainView === 'dns' || domainView === 'ssl') && <Panel title={t('Zone')} label={t('SYNTHETIC')}><div className="field"><label className="sr-only" htmlFor="zone">{t('Zone')}</label><select id="zone" value={zone} onChange={event => setZone(event.target.value)}>{zones.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div></Panel>}
          {domainView === 'dns' && <DnsPanel key={currentZone.id} zone={currentZone} rows={records} demo change={async change => {
            const updated = demoChange(demo.records, currentZone, change)
            setDemo(state => ({...state, records:updated}))
          }}/> }
          {domainView === 'ssl' && <DomainSsl key={currentZone.id} zone={currentZone}/>}
          {domainView === 'registrar' && <RegistrarPanel/>}
          {domainView === 'redirects' && <RedirectPanel demo={redirectDemo} onDemoChange={setRedirectDemo}/>}
        </div> : page === 'network' ? <div className="stack">
          <Panel title={t('Tailnet devices')} label={t('SYNTHETIC')}>
            <div className="record"><span className="status-dot"/><span className="record-name"><strong>workstation</strong><small>192.0.2.17 · {t('control connected')}</small></span><Button onClick={() => void copy('192.0.2.17')}>{t('Copy IP')}</Button></div>
            <div className="record"><span className="status-dot"/><span className="record-name"><strong>relay</strong><small>192.0.2.18 · {t('advertises an exit route')}</small></span><Button aria-pressed={demo.approved} onClick={() => setDemo(state => ({ ...state, approved: !state.approved }))}>{t(demo.approved ? 'Revoke route' : 'Approve route')}</Button></div>
          </Panel>
          <Panel title="Cloudflare Tunnel"><div className="record"><span className="status-dot"/><span className="record-name"><strong>harbor-origin</strong><small>{t('2 connected · 1 disconnected')}</small></span><span className="tag">{t('Degraded')}</span></div></Panel>
        </div> : page === 'tools' ? <div className="stack">
          <Panel title={t('R2 objects')} label={t('SYNTHETIC')}>
            <label className="file-drop" onDragOver={event => event.preventDefault()} onDrop={event => { event.preventDefault(); addDemoFiles(event.dataTransfer.files) }}><ArrowDownToLine size={18}/> {t('Drop files or select files')}<input type="file" multiple onChange={event => { addDemoFiles(event.target.files); event.target.value = '' }}/></label>
            {demo.objects.map(object => <div className="record" key={object.name}><span className="record-name"><strong>{object.name}</strong><small>{object.bytes.toLocaleString(language)} {t('bytes')}</small></span><Button onClick={() => void copy(`https://cdn.harbor.example/${encodeURIComponent(object.name)}`)}>{t('Copy sample link')}</Button><Button variant="danger" onClick={() => setDemo(state => ({...state, objects: state.objects.filter(item => item.name !== object.name)}))}>{t('Remove')}</Button></div>)}
          </Panel>
          <Panel title={t('Forwarding aliases')}><form className="actions" onSubmit={event => { event.preventDefault(); const value = localAlias('harbor.example', aliasPrefix); setDemo(state => ({ ...state, aliases: [...state.aliases, value] })); notify('Demo alias created') }}><label className="sr-only" htmlFor="alias-prefix">{t('Alias prefix')}</label><input id="alias-prefix" value={aliasPrefix} maxLength={24} onChange={event => setAliasPrefix(event.target.value)}/><Button type="submit" variant="default"><Plus size={16}/>{t('Generate alias')}</Button></form>
            {demo.aliases.map(alias => <div className="record" key={alias}><Mail size={16}/><strong className="record-name">{alias}</strong><Button onClick={() => void copy(alias)}>{t('Copy')}</Button></div>)}
          </Panel>
        </div> : <div className="stack">
          <Panel title={t('Deployments')} label={t('SYNTHETIC')}><div className="record"><span className="status-dot"/><span className="record-name"><strong>harbor-web</strong><small>{t('Pages · production · deployed')}</small></span><span className="tag">{t('Success')}</span></div></Panel>
          <Panel title={t('Gateway requests')} label={t('TODAY / UTC')}><div className="record"><Sparkles size={17}/><span className="record-name"><strong>example-gateway</strong><small>{t('84,200 tokens · 72.4% cached · sample aggregates')}</small></span></div></Panel>
        </div>}
      </main>
    </div>
    <nav className="bottom-nav" aria-label={t('Mobile workspace')}>{navigation.filter(item => item.page !== 'domains').map(({ page: key, name, icon: Icon }) =>
      <button key={key} onClick={() => navigate(key)} aria-current={page === key ? 'page' : undefined}><Icon size={19}/>{t(name)}</button>)}</nav>
    {notice && <div className="toast" role="status">{t(notice.key, notice.values)}</div>}
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Portal><Dialog.Overlay className="dialog-overlay"/><Dialog.Content className="palette">
        <Dialog.Title className="sr-only">{t('Command palette')}</Dialog.Title>
        <Dialog.Description className="sr-only">{t('Find a page or domain')}</Dialog.Description>
        <div className="palette-field"><Search size={18}/><input aria-label={t('Search commands')} placeholder={t('Search pages or domains…')} value={query} onChange={event => setQuery(event.target.value)} onKeyDown={event => {
          if (event.key === 'Enter' && commands[0]) { const item = commands[0]; if ('zone' in item && item.zone) { setZone(item.zone); setDomainView('dns') } navigate(item.page) }
        }}/><Dialog.Close asChild><Button variant="ghost" aria-label={t('Close palette')}><X size={16}/></Button></Dialog.Close></div>
        <div className="palette-list">{commands.length ? commands.map(item => <button key={item.title} onClick={() => { if ('zone' in item && item.zone) { setZone(item.zone); setDomainView('dns') } navigate(item.page) }}><span>{t(item.title)}</span><small>{t(item.group)}</small></button>) : <p className="muted">{t('No matching commands.')}</p>}</div>
      </Dialog.Content></Dialog.Portal>
    </Dialog.Root>
  </div>
}

export default App
