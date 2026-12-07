import { lazy, Suspense, useCallback, useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  Activity, ArrowRight, Box, Cable, ChevronRight, CircleHelp, Cloud, Command,
  Globe2, LayoutGrid, RotateCcw, Search, Settings2, Sparkles, X,
} from 'lucide-react'
import { LiveWorkspace } from './features/settings/LiveWorkspace'
import { AndroidNetwork } from './features/settings/AndroidNetwork'
import { Button } from './components/ui/button'
import { LanguageSelector, useLanguage } from './components/Language'
import { commandRank, freshDemo, fuzzy, zones } from './demo/scenario'
import { EmailRouting } from './features/tools/EmailRouting'
import { ShareInbox, useAndroidShare } from './features/tools/ShareInbox'
import { TailnetPanel } from './features/network/TailnetPanel'
import { WorkersAi } from './features/edge/WorkersAi'
import type { DemoMail } from './model/emailRouting'
import type { SentSummary } from './model/resend'
import type { PagesDeployment } from './model/deployments'
import { DnsPanel } from './features/domains/DnsPanel'
import { freshRedirectDemo } from './model/redirects'
import { demoChange, type DomainHit, type DomainTarget, type TunnelHit, type TunnelTarget } from './model/dns'
import { PaletteSearch } from './features/domains/PaletteSearch'
import { androidNative } from './model/android'
import type { IncomingFile } from './model/storage'
import { desktopNative, macMenuBar, readClipboardImage, readMenuBarFile, setNativeShortcut } from './model/desktop'
import { errorText } from './model/live'
import type { Mode, Page } from './model/types'
import { sampleGatewayAnalytics } from './model/gateway'

const Gateways = lazy(() => import('./features/edge/Gateways').then(module => ({default:module.Gateways})))
const Deployments = lazy(() => import('./features/edge/Deployments').then(module => ({default:module.Deployments})))
const Pangolin = lazy(() => import('./features/network/Pangolin').then(module => ({default:module.Pangolin})))
const ZeroTrust = lazy(() => import('./features/network/ZeroTrust').then(module => ({default:module.ZeroTrust})))
const DemoR2 = lazy(() => import('./features/tools/DemoR2').then(module => ({default:module.DemoR2})))
const Resend = lazy(() => import('./features/tools/Resend').then(module => ({default:module.Resend})))
const DomainSsl = lazy(() => import('./features/domains/DomainAssets').then(module => ({default:module.DomainSsl})))
const RegistrarPanel = lazy(() => import('./features/domains/DomainAssets').then(module => ({default:module.RegistrarPanel})))
const RedirectPanel = lazy(() => import('./features/domains/RedirectPanel').then(module => ({default:module.RedirectPanel})))

const shortcutPreference = 'cfdeck.desktop.globalShortcut'

function movePaletteFocus(event: ReactKeyboardEvent, search: HTMLInputElement | null) {
  if (!search || event.nativeEvent.isComposing || event.ctrlKey || event.metaKey || event.altKey) return
  const options = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('[data-command-result]'))
  const start = options.indexOf(event.target as HTMLButtonElement)
  const fromSearch = event.target === search
  if (!options.length || (!fromSearch && start < 0)) return
  let target: HTMLElement | undefined
  if (event.key === 'ArrowDown') target = options[start + 1] ?? search
  if (event.key === 'ArrowUp') target = fromSearch ? options[options.length - 1] : options[start - 1] ?? search
  if (!fromSearch && event.key === 'Home') target = options[0]
  if (!fromSearch && event.key === 'End') target = options[options.length - 1]
  if (target) { event.preventDefault(); target.focus() }
}

const navigation = [
  { page: 'overview', name: 'Overview', icon: LayoutGrid },
  { page: 'domains', name: 'Domains', icon: Globe2 },
  { page: 'network', name: 'Network', icon: Cable },
  { page: 'tools', name: 'Tools', icon: Box },
  { page: 'ai', name: 'Edge & AI', icon: Sparkles },
] as const

const headings: Record<Page, { title: string; detail: string }> = {
  overview: { title: 'Infrastructure overview', detail: 'A single view of your domains, network and edge workloads.' },
  domains: { title: 'Domains & DNS', detail: 'Manage DNS records, proxy settings and redirects.' },
  network: { title: 'Private network', detail: 'Separate reachability, connections and route approval.' },
  tools: { title: 'Tools', detail: 'Work with object storage and forwarding aliases.' },
  ai: { title: 'Edge & AI', detail: 'Follow deployed services and observe gateway traffic.' },
  settings: { title: 'Settings', detail: 'Manage accounts, services and app preferences.' },
}

function Panel({ children, title, label }: React.PropsWithChildren<{ title: string; label?: string }>) {
  return <section className="panel"><div className="panel-head"><h2>{title}</h2>{label && <span className="eyebrow">{label}</span>}</div>{children}</section>
}

function App() {
  const { language, t } = useLanguage()
  const [page, setPage] = useState<Page>('overview')
  const [mode, setMode] = useState<Mode>('live')
  const [demo, setDemo] = useState(freshDemo)
  const [redirectDemo, setRedirectDemo] = useState(freshRedirectDemo)
  const [zone, setZone] = useState(zones[0].id)
  const [domainView, setDomainView] = useState<'dns' | 'ssl' | 'registrar' | 'redirects'>('dns')
  const [open, setOpen] = useState(false)
  const paletteInput = useRef<HTMLInputElement>(null)
  const paletteTrigger = useRef<HTMLButtonElement>(null)
  const previousFocus = useRef<HTMLElement | null>(null)
  const content = useRef<HTMLElement>(null)
  const focusContent = useRef(false)
  const [tunnelTarget,setTunnelTarget]=useState<TunnelTarget>()
  const [domainTarget, setDomainTarget] = useState<DomainTarget>()
  const [demoRecord, setDemoRecord] = useState<string>()
  const [aliasTarget, setAliasTarget] = useState(0)
  const clearLiveTarget = useCallback(() => {setDomainTarget(undefined); setTunnelTarget(undefined); setOpen(false)}, [])

  const [shortcutEnabled, setShortcutEnabled] = useState(false)
  const [shortcutBusy, setShortcutBusy] = useState(false)
  const [shortcutError, setShortcutError] = useState('')
  const [incomingFile, setIncomingFile] = useState<IncomingFile>()
  const desktop = desktopNative()
  const onShareReceived = useCallback(() => { setPage('tools'); setOpen(false) }, [])
  const androidShare = useAndroidShare(onShareReceived)
  const [query, setQuery] = useState('')
  const [demoMail, setDemoMail] = useState<DemoMail>({})
  const [demoSent, setDemoSent] = useState<SentSummary[]>([])
  const [demoDeployments,setDemoDeployments] = useState<PagesDeployment[]>([])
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
        setOpen(true)
      }
    }
    window.addEventListener('keydown', shortcut)
    let disposed = false
    const stops: (() => void)[] = []
    const subscribe = (event: string, action: () => void) => {
      void listen(event, () => { if (!disposed) action() }).then(stop => {
        if (disposed) stop()
        else stops.push(stop)
      }).catch(() => { /* 窗口内操作仍可用。 */ })
    }
    if (macMenuBar()) {
      let readingDrop = false
      let repeatDrop = false
      const receive = () => {
        if (readingDrop) {repeatDrop = true; return}
        readingDrop = true
        void readMenuBarFile().then(file => {
          if (!disposed && file) {
            setIncomingFile({file, source:'menu-bar'}); setPage('tools'); setOpen(false)
          }
        }).catch(problem => {
          if (!disposed) {setNotice({key:errorText(problem)}); setToastId(count => count+1)}
        }).finally(() => {
          readingDrop = false
          if (!disposed && repeatDrop) {repeatDrop = false; receive()}
        })
      }
      subscribe('cfdeck-tray-file', receive)
      subscribe('cfdeck-tray-file-rejected', () => {
        setNotice({key:'Drop a single regular file of 16 MiB or less.'}); setToastId(count => count+1)
      })
      receive()
    }
    if (isTauri()) {
      subscribe('cfdeck-open-settings', openSettings)
      subscribe('cfdeck-open-palette', () => { setQuery(''); setOpen(true) })
      subscribe('cfdeck-open-overview', () => { setPage('overview'); setOpen(false) })
    }
    return () => {
      disposed = true
      stops.forEach(stop => stop())
      window.removeEventListener('keydown', shortcut)
    }
  }, [])
  useEffect(() => {
    if (!toastId) return
    const timer = window.setTimeout(() => setNotice(undefined), 4200)
    return () => window.clearTimeout(timer)
  }, [toastId])

  useEffect(() => {
    if (!desktop) return
    let enabled = false
    try { enabled = window.localStorage.getItem(shortcutPreference) === 'true' }
    catch { /* 可临时开启快捷键。 */ }
    if (!enabled) return
    let active = true
    void setNativeShortcut(true).then(() => {
      if (active) setShortcutEnabled(true)
    }, problem => {
      if (active) setShortcutError(errorText(problem))
    })
    return () => { active = false }
  }, [desktop])

  async function changeShortcut(enabled: boolean) {
    setShortcutBusy(true); setShortcutError('')
    try {
      await setNativeShortcut(enabled)
      setShortcutEnabled(enabled)
      try { window.localStorage.setItem(shortcutPreference, String(enabled)) }
      catch { /* 本次快捷键选择仍然生效。 */ }
    } catch (error) { setShortcutError(errorText(error)) }
    finally { setShortcutBusy(false) }
  }

  const currentZone = zones.find(item => item.id === zone) ?? zones[0]
  const records = demo.records.filter(record => record.name === currentZone.name || record.name.endsWith('.' + currentZone.name))
  const commands: {title:string; group:string; page:Page; zone?:string; record?:string; action?:'clipboard'|'alias'; id?:string}[] = [

    ...navigation.map(item => ({ title: item.name, group: 'Navigate', page: item.page })),
    { title: 'Settings', group: 'Navigate', page: 'settings' as const },
    { title: 'Generate email alias', group: 'Tools', page: 'tools' as const, action: 'alias' as const },
    ...(desktop ? [{ title: 'Upload clipboard image', group: 'Tools', page: 'tools' as const, action: 'clipboard' as const }] : []),
    ...(mode === 'demo'
      ? [...zones.map(item => ({ title: item.name, group: 'Domains', page: 'domains' as const, zone: item.id })),
        ...(query.trim() ? demo.records.filter(row => fuzzy(query, [row.name,row.type,row.content].join(' '))).flatMap(row => {
          const parent = zones.find(zone => row.name === zone.name || row.name.endsWith('.' + zone.name))
          return parent ? [{title:row.name, group:row.type, page:'domains' as const, zone:parent.id, record:row.id, id:row.id}] : []
        }) : [])]
      : []),
  ].map(command => ({command, rank:Math.min(commandRank(query, command.title), commandRank(query, t(command.title)))}))
    .filter(({command,rank}) => rank < 5 || ('record' in command && !!command.record))
    .sort((a,b) => a.rank - b.rank)
    .map(({command}) => command)
  function navigate(next: Page) {setDomainTarget(undefined); setTunnelTarget(undefined); setDemoRecord(undefined); setAliasTarget(0); setPage(next); setOpen(false)}
  function jump(hit: DomainHit) {
    setTunnelTarget(undefined)
    setDomainTarget(previous => ({...hit, sequence:(previous?.sequence ?? 0) + 1}))
    setOpen(false); setPage('domains')
  }
  function jumpTunnel(hit:TunnelHit) {
    setDomainTarget(undefined)
    setTunnelTarget(previous=>({...hit,sequence:(previous?.sequence??0)+1}))
    setOpen(false);setPage('network')
  }
  function runCommand(item: typeof commands[number]) {
    if (item.zone) {
      focusContent.current = !item.record
      setZone(item.zone); setDemoRecord(item.record); setDomainView('dns'); setPage('domains'); setOpen(false)
      return
    }
    if (item.action === 'alias') {
      setPage('tools'); setOpen(false); setAliasTarget(value => value + 1)
      return
    }
    if ('action' in item && item.action === 'clipboard') {
      setOpen(false)
      void readClipboardImage().then(file => {
        setIncomingFile({file, source:'clipboard'})
        navigate('tools')
      }, problem => notify(errorText(problem)))
      return
    }
    focusContent.current = true
    navigate(item.page)
  }
  const metrics = [
    { name: 'Next domain expiry', value: '32', unit: 'days', note: 'harbor.example', icon: Globe2, page: 'domains' },
    { name: 'Tailnet devices', value: '3', unit: '/ 4 online', note: 'Control connection', icon: Cable, page: 'network' },
    { name: 'Tunnel connections', value: '2', unit: 'active', note: '1 disconnected connector', icon: Cloud, page: 'network' },
    { name: 'Gateway cache hit', value: new Intl.NumberFormat(language).format(sampleGatewayAnalytics.hitRate * 100), unit: '%', note: 'Today · UTC', icon: Activity, page: 'ai' },
    { name: 'Tokens today', value: new Intl.NumberFormat(language).format(sampleGatewayAnalytics.tokens / 1000), unit: 'k', note: 'Input + output · UTC', icon: Sparkles, page: 'ai' },
    { name: 'R2 storage', value: '2.38', unit: 'GB', note: 'Standard storage snapshot', icon: Box, page: 'tools' },
    { name: 'Workers AI allowance', value: '8,120', unit: 'Neurons', note: 'Sample remaining today · UTC', icon: Sparkles, page: 'ai' },
  ] as const

  return <div className={androidNative() ? "app-shell android-shell" : "app-shell"}>
    <aside className="sidebar">
      <button className="branding" onClick={() => navigate('overview')}><img src="/cfdeck-logo.jpeg" alt="" /><span>CFDeck<small>{t('Control panel')}</small></span></button>
      <div className="section-caption">{t('Workspace')}</div>
      <nav aria-label={t('Workspace')}>{navigation.map(({ page: key, icon: Icon, name }) =>
        <button key={key} onClick={() => navigate(key)} aria-current={page === key ? 'page' : undefined}><Icon size={17}/>{t(name)}</button>)}
      </nav>
      <div className="sidebar-end">
        <button className="settings-link" aria-keyshortcuts="Meta+, Control+," onClick={() => navigate('settings')} aria-current={page === 'settings' ? 'page' : undefined}><Settings2 size={17}/> {t('Settings')}</button>
      </div>
    </aside>
    <div className="workspace">
      <header className="topbar">
        <span className="breadcrumb">{t('Workspace')} <ChevronRight size={14}/> <strong>{t(headings[page].title)}</strong></span>
        <button ref={paletteTrigger} className="search-trigger" onClick={() => { setQuery(''); setOpen(true) }} aria-haspopup="dialog" aria-label={t('Open command palette')}><Search size={15}/><span>{t('Find anything')}</span><kbd><Command size={10}/> K</kbd></button>
        {mode === 'demo' && <button className="sample-chip" onClick={() => { setNotice(undefined); setIncomingFile(undefined); setMode('live'); navigate('overview') }}>{t('Close sample workspace')}</button>}
        <button className="topbar-settings" onClick={() => navigate('settings')} aria-label={t('Settings')}><Settings2 size={17}/></button>
      </header>
      <main id="content" ref={content} className="content" tabIndex={-1}>
        <div className="hero">
          {mode === 'demo' && <span className="eyebrow"><span className="accent-line"/>{t('Sample workspace')}</span>}
          <h1>{t(headings[page].title)}</h1><p>{t(headings[page].detail)}</p>
        </div>
        {page === 'settings' && <div className="language-settings stack"><LanguageSelector/>
          {androidNative() && <AndroidNetwork/>}
          {desktop && <Panel title={t('Desktop shortcuts')}>
            <label className="inline-label"><input type="checkbox" checked={shortcutEnabled} disabled={shortcutBusy}
              onChange={event => void changeShortcut(event.target.checked)}/>{t('Open the command palette from any app')}</label>
            <p className="muted">{t('Uses ⌘K on macOS and Ctrl+K on Windows. Enable it if you want CFDeck to receive that shortcut outside its window.')}</p>
            {shortcutError && <p className="notice" role="alert">{t(shortcutError)}</p>}
          </Panel>}
        </div>}
        {(page === 'domains' || page === 'network') && <nav className="actions mobile-network-views" aria-label={t('Network views')}>
          <Button onClick={() => navigate('network')} aria-pressed={page === 'network'}>{t('Private network')}</Button>
          <Button onClick={() => navigate('domains')} aria-pressed={page === 'domains'}>{t('Domains & DNS')}</Button>
        </nav>}
        {page === 'tools' && <ShareInbox snapshot={androidShare.snapshot} onRemove={androidShare.remove} onFile={file => {
          setIncomingFile({file, source:'share'})
        }}/>}
        {mode === 'live' ? <LiveWorkspace page={page} domainTarget={domainTarget} tunnelTarget={tunnelTarget} clearDomainTarget={clearLiveTarget} aliasTarget={aliasTarget} incomingFile={incomingFile} onIncomingConsumed={() => setIncomingFile(undefined)} onNavigate={navigate} onSettings={() => navigate('settings')} onDemo={() => { setNotice(undefined); setIncomingFile(undefined); setMode('demo'); navigate('overview') }} /> : page === 'settings' ? <Panel title={t('Sample workspace')}>
          <p className="muted">{t('Changes to sample data stay in this window.')}</p>
          <div className="actions">
            <Button onClick={() => { setDemo(freshDemo()); setIncomingFile(undefined); setRedirectDemo(freshRedirectDemo()); setDemoMail({}); setDemoSent([]); setDemoDeployments([]); notify('Demo workspace reset') }}><RotateCcw size={15}/>{t('Reset Demo')}</Button>
          </div>
        </Panel> : page === 'overview' ? <>
          <div className="metrics">{metrics.map(({ name, value, unit, note, icon: Icon, page }) => <button className="metric" key={name} onClick={() => navigate(page)}>
            <span className="metric-top"><Icon size={17}/>{t(name)}<ArrowRight size={15} className="metric-arrow"/></span>
            <span className="metric-value">{value} <small>{t(unit)}</small></span>
            <span className="metric-note">{t(note)}</span>
          </button>)}</div>
          <div className="notice"><CircleHelp size={18}/><span>{t('Changes to sample data stay in this window.')}</span><Button variant="ghost" onClick={() => { setDomainView('dns'); navigate('domains') }}>{t('View sample DNS')} <ArrowRight size={15}/></Button></div>
        </> : page === 'domains' ? <div className="stack">
          <nav className="actions domain-views" aria-label={t('Domain views')}>
            <Button onClick={() => {setDomainView('dns'); setDemoRecord(undefined)}} aria-pressed={domainView === 'dns'}>{t('DNS records')}</Button>
            <Button onClick={() => setDomainView('ssl')} aria-pressed={domainView === 'ssl'}>{t('SSL certificates')}</Button>
            <Button onClick={() => setDomainView('registrar')} aria-pressed={domainView === 'registrar'}>Registrar</Button>
            <Button onClick={() => setDomainView('redirects')} aria-pressed={domainView === 'redirects'}>{t('Bulk Redirects')}</Button>
          </nav>
          {(domainView === 'dns' || domainView === 'ssl') && <Panel title={t('Zone')} label={t('SYNTHETIC')}><div className="field"><label className="sr-only" htmlFor="zone">{t('Zone')}</label><select id="zone" value={zone} onChange={event => {setZone(event.target.value);setDemoRecord(undefined)}}>{zones.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div></Panel>}
          {domainView === 'dns' && <DnsPanel key={currentZone.id} zone={currentZone} rows={demoRecord ? records.filter(item => item.id === demoRecord) : records} endSearch={demoRecord ? () => setDemoRecord(undefined) : undefined} demo change={async change => {
            const updated = demoChange(demo.records, currentZone, change)
            setDemo(state => ({...state, records:updated}))
          }}/> }
          {domainView === 'ssl' && <Suspense fallback={<p aria-busy="true">{t('Loading certificates…')}</p>}><DomainSsl key={currentZone.id} zone={currentZone}/></Suspense>}
          {domainView === 'registrar' && <Suspense fallback={<p aria-busy="true">{t('Loading registrations…')}</p>}><RegistrarPanel/></Suspense>}
          {domainView === 'redirects' && <Suspense fallback={<p aria-busy="true">{t('Bulk Redirects')}</p>}><RedirectPanel demo={redirectDemo} onDemoChange={setRedirectDemo}/></Suspense>}
        </div> : page === 'network' ? <div className="stack">
          <TailnetPanel demoApproved={demo.approved} onDemoChange={approved => setDemo(state => ({...state,approved}))}/>
          <Suspense fallback={<p aria-busy="true">{t('Loading Cloudflare tunnels…')}</p>}><ZeroTrust/></Suspense>
          <Suspense fallback={<p aria-busy="true">{t('Loading Pangolin resources…')}</p>}><Pangolin/></Suspense>
        </div> : page === 'tools' ? <div className="stack">
          <Suspense fallback={<p aria-busy="true">{t('Loading objects…')}</p>}>
            <DemoR2 demo={demo} update={next => setDemo(state => ({...state,...next}))}
              incomingFile={incomingFile} consume={() => setIncomingFile(undefined)}/>
          </Suspense>
          <EmailRouting aliasTarget={aliasTarget} demo={demoMail} onDemoChange={setDemoMail}/>
          <Suspense fallback={<p aria-busy="true">{t('Loading Resend…')}</p>}><Resend demo={demoSent} onDemoSend={sent => setDemoSent(items => [sent, ...items])}/></Suspense>
        </div> : <div className="stack">
          <Suspense fallback={<p aria-busy="true">{t('Loading deployment tools…')}</p>}><Deployments demo={demoDeployments} onDemoRetry={deployment=>setDemoDeployments(items=>[deployment,...items])}/></Suspense>
          <Suspense fallback={<p aria-busy="true">{t('Loading AI gateways…')}</p>}><Gateways/></Suspense>
          <WorkersAi/>
        </div>}
      </main>
    </div>
    <nav className="bottom-nav" aria-label={t('Mobile workspace')}>{navigation.filter(item => item.page !== 'domains').map(({ page: key, name, icon: Icon }) =>
      <button key={key} onClick={() => navigate(key)} aria-current={page === key || (page === 'domains' && key === 'network') ? 'page' : undefined}><Icon size={19}/>{t(name)}</button>)}</nav>
    {notice && <div className="toast" role="status">{t(notice.key, notice.values)}</div>}
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Portal><Dialog.Overlay className="dialog-overlay"/><Dialog.Content className="palette"
        onKeyDown={event => movePaletteFocus(event, paletteInput.current)}
        onOpenAutoFocus={event => {
          event.preventDefault()
          previousFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
          focusContent.current = false
          paletteInput.current?.focus()
        }}
        onCloseAutoFocus={event => {
          event.preventDefault()
          if (focusContent.current) content.current?.focus({preventScroll:true})
          else if (document.activeElement === document.body || !document.activeElement?.isConnected) {
            const prior = previousFocus.current
            if (prior && prior !== document.body && prior.isConnected) prior.focus({preventScroll:true})
            else paletteTrigger.current?.focus({preventScroll:true})
          }
        }}>
        <Dialog.Title className="sr-only">{t('Command palette')}</Dialog.Title>
        <Dialog.Description className="sr-only">{t('Find a page or domain')}</Dialog.Description>
        <div className="palette-field"><Search size={18}/><input ref={paletteInput} form={mode === 'live' ? 'palette-network-search' : undefined} aria-label={t('Search commands')} placeholder={t('Search pages, domains or tunnels…')} value={query} onChange={event => setQuery(event.target.value)} onKeyDown={event => {
          if (event.key === 'Enter' && !event.nativeEvent.isComposing && commands[0]) {event.preventDefault();runCommand(commands[0])}
        }}/><Dialog.Close asChild><Button variant="ghost" aria-label={t('Close palette')}><X size={16}/></Button></Dialog.Close></div>
        <div className="palette-list">{commands.length ? commands.map(item => <button type="button" data-command-result key={item.id ?? item.title} onClick={() => runCommand(item)}><span>{t(item.title)}</span><small>{t(item.group)}</small></button>) : <p className="muted">{t('No matching commands.')}</p>}{mode === 'live' && open && isTauri() && <PaletteSearch query={query} jump={jump} jumpTunnel={jumpTunnel}/>}</div>
      </Dialog.Content></Dialog.Portal>
    </Dialog.Root>
  </div>
}

export default App
