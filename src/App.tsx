import { useEffect, useMemo, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import {
  Activity, ArrowDownToLine, ArrowRight, Box, Cable, ChevronRight, CircleHelp, Cloud, Command,
  Globe2, LayoutGrid, Mail, Plus, RotateCcw, Search, Settings2, ShieldCheck, Sparkles, X,
} from 'lucide-react'
import { isTauri } from '@tauri-apps/api/core'
import { Button } from './components/ui/button'
import { freshDemo, fuzzy, localAlias, setProxy, zones } from './demo/scenario'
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
  settings: { title: 'Workspace settings', detail: 'Choose the environment to manage.' },
}

function Panel({ children, title, label }: React.PropsWithChildren<{ title: string; label?: string }>) {
  return <section className="panel"><div className="panel-head"><h2>{title}</h2>{label && <span className="eyebrow">{label}</span>}</div>{children}</section>
}

function App() {
  const [page, setPage] = useState<Page>('overview')
  const [mode, setMode] = useState<Mode>('demo')
  const [demo, setDemo] = useState(freshDemo)
  const [zone, setZone] = useState(zones[0].id)
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [aliasPrefix, setAliasPrefix] = useState('shop')
  const [notice, setNotice] = useState('')
  const [toastId, setToastId] = useState(0)
  function notify(message: string) { setNotice(message); setToastId(count => count + 1) }

  useEffect(() => {
    function openPalette(event: KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault()
        setQuery('')
        setOpen(value => !value)
      }
    }
    window.addEventListener('keydown', openPalette)
    return () => window.removeEventListener('keydown', openPalette)
  }, [])
  useEffect(() => {
    if (!toastId) return
    const timer = window.setTimeout(() => setNotice(''), 4200)
    return () => window.clearTimeout(timer)
  }, [toastId])

  const currentZone = zones.find(item => item.id === zone) ?? zones[0]
  const records = demo.records.filter(record => record.name === currentZone.name || record.name.endsWith('.' + currentZone.name))
  const commands = useMemo(() => [
    ...navigation.map(item => ({ title: item.name, group: 'Navigate', page: item.page })),
    { title: 'Workspace settings', group: 'Navigate', page: 'settings' as const },
    ...(mode === 'demo'
      ? zones.map(item => ({ title: item.name, group: 'Domains', page: 'domains' as const, zone: item.id }))
      : []),
  ].filter(command => fuzzy(query, command.title)), [query, mode])
  function navigate(next: Page) { setPage(next); setOpen(false) }
  async function copy(value: string) {
    try { await navigator.clipboard.writeText(value); notify('Copied to clipboard') }
    catch { notify('Clipboard is unavailable in this window') }
  }
  function addDemoFiles(files: FileList | null) {
    if (!files?.length) return
    const entries = Array.from(files, file => ({ name: file.name, bytes: file.size }))
    setDemo(state => ({ ...state, objects: [...state.objects.filter(old => !entries.some(file => file.name === old.name)), ...entries] }))
    notify(`Simulated upload · ${entries.length} file(s)`)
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
      <button className="branding" onClick={() => navigate('overview')}><img src="/cfdeck-logo.jpeg" alt="" /><span>CFDeck<small>Control panel</small></span></button>
      <div className="section-caption">Workspace</div>
      <nav aria-label="Workspace">{navigation.map(({ page: key, icon: Icon, name }) =>
        <button key={key} onClick={() => navigate(key)} aria-current={page === key ? 'page' : undefined}><Icon size={17}/>{name}</button>)}
      </nav>
      <div className="sidebar-end">
        <button className="settings-link" onClick={() => navigate('settings')} aria-current={page === 'settings' ? 'page' : undefined}><Settings2 size={17}/> Settings</button>
        <div className="sidebar-status"><span className="status-dot"/>{mode === 'demo' ? 'Local demo workspace' : 'Live workspace'}</div>
      </div>
    </aside>
    <div className="workspace">
      <header className="topbar">
        <span className="breadcrumb">Workspace <ChevronRight size={14}/> <strong>{headings[page].title}</strong></span>
        <button className="search-trigger" onClick={() => { setQuery(''); setOpen(true) }} aria-label="Open command palette"><Search size={15}/><span>Find anything</span><kbd><Command size={10}/> K</kbd></button>
        <button className="mode-chip" onClick={() => navigate('settings')}><span className="status-dot"/>{mode === 'demo' ? 'Demo' : 'Live'}</button>
      </header>
      <main id="content" className="content">
        <div className="hero">
          <span className="eyebrow"><span className="accent-line"/>{mode === 'demo' ? 'Sample workspace' : 'Personal workspace'}</span>
          <h1>{headings[page].title}</h1><p>{headings[page].detail}</p>
        </div>
        {page === 'settings' ? <Panel title="Workspace mode">
          <p className="muted">Demo actions only modify synthetic data in this window.</p>
          <div className="actions">
            <Button variant={mode === 'demo' ? 'default' : 'outline'} onClick={() => { setMode('demo'); navigate('overview') }}>Open Demo</Button>
            <Button variant={mode === 'live' ? 'default' : 'outline'} onClick={() => { setMode('live'); navigate('overview') }}>Open Live</Button>
            <Button onClick={() => { setDemo(freshDemo()); notify('Demo workspace reset') }}><RotateCcw size={15}/>Reset Demo</Button>
          </div>
          <div className="notice"><ShieldCheck size={18}/><span>{isTauri() ? 'Native desktop window' : 'Browser preview'} · Live connection setup is not available in this build.</span></div>
        </Panel> : mode === 'live' ? <Panel title="No connected profiles">
          <p className="muted">This build contains the Demo foundation. No provider requests have been sent.</p>
          <Button onClick={() => navigate('settings')}>Workspace settings <ArrowRight size={15}/></Button>
        </Panel> : page === 'overview' ? <>
          <div className="metrics">{metrics.map(({ name, value, unit, note, icon: Icon, page }) => <button className="metric" key={name} onClick={() => navigate(page)}>
            <span className="metric-top"><Icon size={17}/>{name}<ArrowRight size={15} className="metric-arrow"/></span>
            <span className="metric-value">{value} <small>{unit}</small></span>
            <span className="metric-note">{note}</span>
          </button>)}</div>
          <div className="notice"><CircleHelp size={18}/><span><strong>Explore without connecting an account.</strong> The values and changes in this workspace are local examples.</span><Button variant="ghost" onClick={() => navigate('domains')}>Try DNS <ArrowRight size={15}/></Button></div>
        </> : page === 'domains' ? <Panel title="DNS records" label="SYNTHETIC">
          <div className="field"><label htmlFor="zone">Zone</label><select id="zone" value={zone} onChange={event => setZone(event.target.value)}>{zones.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
          <div className="records">{records.map(record => <div className="record" key={record.id}><span className="tag">{record.type}</span><span className="record-name"><strong>{record.name}</strong><small>{record.content} · TTL {record.ttl === 1 ? 'Auto' : record.ttl}</small></span>
            {record.proxiable ? <Button variant={record.proxied ? 'default' : 'outline'} aria-pressed={record.proxied} onClick={() => { setDemo(state => ({ ...state, records: setProxy(state.records, record.id) })); notify('Demo DNS updated') }}><Cloud size={15}/>{record.proxied ? 'Proxied' : 'DNS only'}</Button> : <span className="muted">DNS only</span>}</div>)}</div>
        </Panel> : page === 'network' ? <div className="stack">
          <Panel title="Tailnet devices" label="SYNTHETIC">
            <div className="record"><span className="status-dot"/><span className="record-name"><strong>workstation</strong><small>192.0.2.17 · control connected</small></span><Button onClick={() => void copy('192.0.2.17')}>Copy IP</Button></div>
            <div className="record"><span className="status-dot"/><span className="record-name"><strong>relay</strong><small>192.0.2.18 · advertises an exit route</small></span><Button aria-pressed={demo.approved} onClick={() => setDemo(state => ({ ...state, approved: !state.approved }))}>{demo.approved ? 'Revoke route' : 'Approve route'}</Button></div>
          </Panel>
          <Panel title="Cloudflare Tunnel"><div className="record"><span className="status-dot"/><span className="record-name"><strong>harbor-origin</strong><small>2 connected · 1 disconnected</small></span><span className="tag">Degraded</span></div></Panel>
        </div> : page === 'tools' ? <div className="stack">
          <Panel title="R2 objects" label="SYNTHETIC">
            <label className="file-drop" onDragOver={event => event.preventDefault()} onDrop={event => { event.preventDefault(); addDemoFiles(event.dataTransfer.files) }}><ArrowDownToLine size={18}/> Drop files or select files<input type="file" multiple onChange={event => { addDemoFiles(event.target.files); event.target.value = '' }}/></label>
            {demo.objects.map(object => <div className="record" key={object.name}><span className="record-name"><strong>{object.name}</strong><small>{object.bytes.toLocaleString()} bytes</small></span><Button onClick={() => void copy(`https://cdn.harbor.example/${encodeURIComponent(object.name)}`)}>Copy sample link</Button><Button variant="danger" onClick={() => setDemo(state => ({...state, objects: state.objects.filter(item => item.name !== object.name)}))}>Remove</Button></div>)}
          </Panel>
          <Panel title="Forwarding aliases"><form className="actions" onSubmit={event => { event.preventDefault(); const value = localAlias('harbor.example', aliasPrefix); setDemo(state => ({ ...state, aliases: [...state.aliases, value] })); notify('Demo alias created') }}><label className="sr-only" htmlFor="alias-prefix">Alias prefix</label><input id="alias-prefix" value={aliasPrefix} maxLength={24} onChange={event => setAliasPrefix(event.target.value)}/><Button type="submit" variant="default"><Plus size={16}/>Generate alias</Button></form>
            {demo.aliases.map(alias => <div className="record" key={alias}><Mail size={16}/><strong className="record-name">{alias}</strong><Button onClick={() => void copy(alias)}>Copy</Button></div>)}
          </Panel>
        </div> : <div className="stack">
          <Panel title="Deployments" label="SYNTHETIC"><div className="record"><span className="status-dot"/><span className="record-name"><strong>harbor-web</strong><small>Pages · production · deployed</small></span><span className="tag">Success</span></div></Panel>
          <Panel title="Gateway requests" label="TODAY / UTC"><div className="record"><Sparkles size={17}/><span className="record-name"><strong>example-gateway</strong><small>84,200 tokens · 72.4% cached · sample aggregates</small></span></div></Panel>
        </div>}
      </main>
    </div>
    <nav className="bottom-nav" aria-label="Mobile workspace">{navigation.filter(item => item.page !== 'domains').map(({ page: key, name, icon: Icon }) =>
      <button key={key} onClick={() => navigate(key)} aria-current={page === key ? 'page' : undefined}><Icon size={19}/>{name}</button>)}</nav>
    {notice && <div className="toast" role="status">{notice}</div>}
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Portal><Dialog.Overlay className="dialog-overlay"/><Dialog.Content className="palette">
        <Dialog.Title className="sr-only">Command palette</Dialog.Title>
        <Dialog.Description className="sr-only">Find a page or domain</Dialog.Description>
        <div className="palette-field"><Search size={18}/><input aria-label="Search commands" placeholder="Search pages or domains…" value={query} onChange={event => setQuery(event.target.value)} onKeyDown={event => {
          if (event.key === 'Enter' && commands[0]) { const item = commands[0]; if ('zone' in item && item.zone) setZone(item.zone); navigate(item.page) }
        }}/><Dialog.Close asChild><Button variant="ghost" aria-label="Close palette"><X size={16}/></Button></Dialog.Close></div>
        <div className="palette-list">{commands.length ? commands.map(item => <button key={item.title} onClick={() => { if ('zone' in item && item.zone) setZone(item.zone); navigate(item.page) }}><span>{item.title}</span><small>{item.group}</small></button>) : <p className="muted">No matching commands.</p>}</div>
      </Dialog.Content></Dialog.Portal>
    </Dialog.Root>
  </div>
}

export default App
