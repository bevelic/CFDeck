const escape = (value) => String(value).replace(/[&<>"']/g, (char) => ({
  '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
})[char])

const icons = {
  arrow: '<path d="M4 8h8m-3-3 3 3-3 3"/>',
  external: '<path d="M5 11 11 5M5 5h6v6"/>',
  download: '<path d="M8 2.5v7m-3-3 3 3 3-3M3.5 11v2.5h9V11"/>',
  play: '<path d="m6 3.5 6.5 4.5L6 12.5z"/>',
  expand: '<path d="M6 3H3v3m7-3h3v3M3 10v3h3m4 0h3v-3"/>',
  close: '<path d="m4 4 8 8m0-8-8 8"/>',
  pause: '<path d="M6 4v8m4-8v8"/>',
  macos: '<rect x="2.5" y="3" width="11" height="8" rx="1.4"/><path d="M5.5 13.5h5M8 11v2.5"/>',
  windows: '<path d="M2.5 2.5h4.5V7H2.5zm6.5 0h4.5V7H9zm-6.5 6.5h4.5v4.5H2.5zm6.5 0h4.5v4.5H9z"/>',
  android: '<rect x="4.5" y="2" width="7" height="12" rx="1.5"/><path d="M7 11.5h2"/>',
  overview: '<rect x="2.5" y="2.5" width="4" height="4" rx=".5"/><rect x="9.5" y="2.5" width="4" height="4" rx=".5"/><rect x="2.5" y="9.5" width="4" height="4" rx=".5"/><rect x="9.5" y="9.5" width="4" height="4" rx=".5"/>',
  domains: '<circle cx="8" cy="8" r="5.5"/><path d="M2.5 8h11M8 2.5c3.1 3 3.1 8 0 11-3.1-3-3.1-8 0-11z"/>',
  network: '<circle cx="8" cy="4" r="1.5"/><circle cx="3.5" cy="11.5" r="1.5"/><circle cx="12.5" cy="11.5" r="1.5"/><path d="m7.2 5.4-2.9 4.7m4.5-4.7 2.9 4.7M5 11.5h6"/>',
  file: '<path d="M3.5 2.5H9l3.5 3.5v7.5h-9zM9 2.5V6h3.5M6 9h4M6 11h3"/>',
}
const icon = (id, extra = '') => `<svg aria-hidden="true" ${extra} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round">${icons[id]}</svg>`
const button = (label, href, style, symbol) => `<a class="button ${style}" href="${escape(href)}">${escape(label)}${icon(symbol)}</a>`
const kicker = (label) => `<p class="kicker">${escape(label)}</p>`

function visual(id, label) {
  const sample = {
    dns: '<div class="dns-art"><span>A</span><span>192.0.2.42</span><span>TTL</span><i></i></div>',
    storage: `<div class="storage-art">${icon('file')}<span>screenshot.webp</span><b>↗</b></div>`,
    network: '<svg viewBox="0 0 250 65" fill="none"><path d="M21 43h39c21 0 17-22 38-22h52c21 0 17 22 38 22h41M125 21v31" stroke="currentColor" stroke-opacity=".5" stroke-dasharray="4 4"/><circle cx="21" cy="43" r="4" fill="currentColor"/><circle cx="125" cy="21" r="13" stroke="currentColor" stroke-opacity=".35"/><circle cx="125" cy="21" r="5" fill="currentColor"/><circle cx="229" cy="43" r="4" fill="currentColor"/><circle cx="125" cy="52" r="3" fill="currentColor"/></svg>',
    mail: '<div class="mail-art"><span>✉</span><strong>shop.x8a@</strong><span class="visual-caret"></span></div>',
    ai: '<svg viewBox="0 0 250 65" fill="none" preserveAspectRatio="none"><path d="M0 58h250M0 37h250M0 16h250" stroke="currentColor" stroke-opacity=".15"/><path d="M0 51C18 48 29 55 43 43S63 30 74 36 89 50 99 39 111 21 126 28 147 48 159 34 172 16 186 23 207 36 219 23s17-7 31-17" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke"/></svg>',
  }
  return `<div aria-hidden="true" class="feature-art art-${id}">${sample[id]}<span class="visual-label">${escape(label)}</span></div>`
}

function sky() {
  const paths = Array.from({ length: 16 }, (_, i) => `<path d="M-125 ${277 + i * 12}C${135 + i * 8} ${715 - i * 19} ${287 + i * 8} ${119 + i * 16} ${537 + i * 9} ${370 + i * 6}S${957 + i * 5} ${665 - i * 17} 1500 ${186 + i * 15}"/>`).join('')
  return `<div class="sky" aria-hidden="true"><div class="sky-grid"></div><div class="sky-glow glow-a"></div><div class="sky-glow glow-b"></div><svg class="sky-lines" viewBox="0 0 1440 690" preserveAspectRatio="xMidYMid slice" fill="none"><defs><linearGradient id="orbit" x1="0" y1="244" x2="1440" y2="500" gradientUnits="userSpaceOnUse"><stop stop-color="#45d6fa" stop-opacity=".07"/><stop offset=".23" stop-color="#6596fc" stop-opacity=".46"/><stop offset=".52" stop-color="#8870ef" stop-opacity=".07"/><stop offset=".77" stop-color="#db80e6" stop-opacity=".3"/><stop offset="1" stop-color="#ffb582" stop-opacity=".42"/></linearGradient></defs><g stroke="url(#orbit)">${paths}</g></svg><i class="star star-a"></i><i class="star star-b"></i><i class="star star-c"></i><i class="star star-d"></i></div>`
}

function showcase({ config, content: c, assets }) {
  // 默认展示第一张图。关闭 JavaScript 时，其余实图依然可用原生链接打开。
  const tabs = config.screens.map(({ id, image }) => `<a class="shot-tab" href="${assets}${escape(image)}" data-showcase-tab="${escape(id)}">${icon(icons[id] ? id : 'overview')}${escape(c.showcase.screens[id].label)}</a>`).join('')
  const panels = config.screens.map(({ id, image }, index) => {
    const screen = c.showcase.screens[id]
    return `<div id="shot-${escape(id)}" class="shot-panel" data-showcase-panel="${escape(id)}"${index ? ' hidden' : ''}><figure><a class="shot-image" href="${assets}${escape(image)}" data-expand aria-label="${escape(c.showcase.expand)} · ${escape(screen.label)}"><img ${index ? 'loading="lazy"' : 'fetchpriority="high"'} src="${assets}${escape(image)}" width="1513" height="1050" alt="${escape(screen.alt)}"><span class="expand-icon">${icon('expand')}</span></a><figcaption><span>${escape(c.showcase.caption)}</span><span>${escape(screen.note)}</span></figcaption></figure></div>`
  }).join('')
  return `<section id="showcase" class="showcase shell" aria-labelledby="showcase-title">
  <h2 id="showcase-title" class="kicker">${escape(c.showcase.eyebrow)}</h2>
  <div class="demo-window">
    <div class="window-bar"><div class="window-dots" aria-hidden="true"><i></i><i></i><i></i></div><div class="shot-tabs" role="group" aria-label="${escape(c.showcase.label)}" data-showcase-tabs>${tabs}</div><span class="demo-badge"><i></i>${escape(c.showcase.demo)}</span></div>
    ${panels}
  </div>
  <dialog class="lightbox" aria-label="${escape(c.showcase.expand)}" data-lightbox><div class="lightbox-body"><form method="dialog"><button type="submit">${icon('close')}${escape(c.showcase.close)}</button></form><img src="${assets}${escape(config.screens[0].image)}" alt=""></div></dialog>
</section>`
}

export function renderPage({ config, content: c, locale, locales, version, cssVersion = '' }) {
  const published = config.release.status === 'published'
  const route = locales[locale]
  const prefix = route ? '../' : './'
  const assets = `${prefix}assets/`
  const repo = `https://github.com/${config.repository}`
  const releases = `${repo}/releases`
  const downloads = `${releases}/download/v${version}`
  const ref = `${repo}/blob/main`
  const canonical = `${config.url}/${route}`
  const cover = `${config.url}/assets/${config.screens[0].image}`
  const languageLinks = Object.entries(locales).map(([lang, path]) => `<a href="${prefix}${path}" lang="${lang}" hreflang="${lang}"${lang === locale ? ' aria-current="page"' : ''}>${lang === 'zh-CN' ? '中文' : 'EN'}</a>`).join('')
  const alternates = Object.entries(locales).map(([lang, path]) => `<link rel="alternate" hreflang="${lang}" href="${escape(config.url)}/${path}">`).join('\n')
  const features = Object.entries(c.workflows.cards).map(([id, card], index) => `<article class="feature feature-${id}" data-reveal><div class="feature-top"><span class="feature-tag">${escape(card.tag)}</span><span class="feature-index" aria-hidden="true">0${index + 1}</span></div>${visual(id, card.visual)}<h3>${escape(card.title)}</h3><p>${escape(card.text)}</p></article>`).join('')
  const integrations = Object.entries(config.integrations).map(([id, names]) => `<div class="integration-group"><p id="integrations-${escape(id)}">${escape(c.integrations[id])}</p><ul aria-labelledby="integrations-${escape(id)}">${names.map(name => `<li>${escape(name)}</li>`).join('')}</ul></div>`).join('')
  const platforms = config.platforms.map(({ id, architecture, packages }) => {
    const name = { macos: 'macOS', windows: 'Windows', android: 'Android' }[id]
    const links = packages.map(({ type, suffix }) => {
      const label = `${c.start.downloadLabel} ${name} ${type}`
      return published ? `<a class="package" href="${escape(`${downloads}/CFDeck-${version}-${suffix}`)}" aria-label="${escape(label)}">${escape(type)}${icon('download')}</a>` : `<span class="package">${escape(type)}</span>`
    }).join('')
    return `<li class="platform"><span class="platform-icon">${icon(id)}</span><h3>${name}</h3><p>${escape(architecture)}</p><div class="packages">${links}</div>${published ? '' : `<p class="pending">${escape(c.start.pending)}</p>`}</li>`
  }).join('')
  return `<!doctype html>
<html lang="${locale}" data-locale="${locale}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#0b0b15">
<title>${escape(c.title)}</title>
<meta name="description" content="${escape(c.description)}">
<link rel="canonical" href="${escape(canonical)}">
${alternates}
<link rel="alternate" hreflang="x-default" href="${escape(config.url)}/">
<meta property="og:type" content="website">
<meta property="og:site_name" content="${escape(config.name)}">
<meta property="og:locale" content="${locale === 'zh-CN' ? 'zh_CN' : 'en_US'}">
<meta property="og:title" content="${escape(c.title)}">
<meta property="og:description" content="${escape(c.description)}">
<meta property="og:url" content="${escape(canonical)}">
<meta property="og:image" content="${escape(cover)}">
<meta property="og:image:alt" content="${escape(c.showcase.screens[config.screens[0].id].alt)}">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" type="image/png" href="${assets}mark.png">
<link rel="stylesheet" href="${assets}site.css${cssVersion ? `?v=${escape(cssVersion)}` : ''}">
<script type="module" src="${assets}site.js"></script>
</head>
<body>
<a class="skip" href="#content">${escape(c.navigation.skip)}</a>
<header class="site-header"><div class="header-inner shell">
<a class="brand" href="${prefix}${route}"><img src="${assets}mark.png" width="32" height="32" alt=""><span>${escape(config.name)}</span></a>
<nav class="header-nav"><a href="#showcase">${escape(c.navigation.showcase)}</a><a href="#workflows">${escape(c.navigation.workflows)}</a><a href="#start">${escape(c.navigation.start)}</a></nav>
<div class="header-tools"><div class="language">${languageLinks}</div><a class="repo" href="${repo}">GitHub${icon('external')}</a></div>
</div></header>
<main id="content">
<div class="opening">
${sky()}
<section class="hero shell" aria-labelledby="hero-title">
  <p class="eyebrow"><i></i>${escape(c.hero.eyebrow)}</p>
  <h1 id="hero-title">
    <span class="hero-line">${escape(c.hero.lineOne)}</span>
    <span class="hero-line hero-accent">${escape(c.hero.lineTwo)}</span>
  </h1>
  <p class="hero-text">${escape(c.hero.description)}</p>
  <div class="button-row">${button(published ? c.hero.primaryPublished : c.hero.primary, published ? '#start' : '#showcase', 'button-primary', 'arrow')}${button(c.hero.secondary, repo, 'button-secondary', 'external')}</div>
  <a class="release-pill" href="#start"><span>v${escape(version)}</span><i></i>${escape(published ? c.hero.published : c.hero.preview)}</a>
</section>
${showcase({ config, content: c, assets })}
</div>
<div class="integrations shell">${integrations}</div>
<section id="workflows" class="workflows shell" aria-labelledby="workflows-title">
  <div class="section-head" data-reveal>${kicker(c.workflows.eyebrow)}<h2 id="workflows-title">${escape(c.workflows.title)}</h2><p>${escape(c.workflows.description)}</p></div>
  <div class="feature-grid">${features}</div>
</section>
<section id="start" class="start shell" aria-labelledby="start-title">
  <div class="start-surface">
  <div class="section-head" data-reveal>${kicker(c.start.eyebrow)}<h2 id="start-title">${escape(c.start.title)}</h2><p>${escape(c.start.description)}</p></div>
  <p class="release-note"><i></i>${escape(published ? c.start.publishedNote : c.start.previewNote)}</p>
  <ul class="platform-grid" aria-label="${escape(c.start.downloads)}">${platforms}</ul>
  <div class="button-row">${button(published ? c.start.releases : c.start.guide, published ? `${releases}/tag/v${version}` : `${ref}/docs/development.md`, 'button-primary', published ? 'external' : 'arrow')}${button(published ? c.start.checksums : c.start.releases, published ? `${downloads}/SHA256SUMS` : releases, 'button-secondary', published ? 'download' : 'external')}</div>
  </div>
</section>
</main>
<footer class="site-footer shell">
  <div><a class="brand" href="${prefix}${route}"><img src="${assets}mark.png" width="32" height="32" alt=""><span>${escape(config.name)}</span></a><p>${escape(c.footer.description)}</p></div>
  <div class="footer-links"><a href="${repo}">GitHub</a><a href="${ref}/LICENSE">${escape(c.footer.license)}</a><a href="${ref}/docs/development.md">${escape(c.footer.guide)}</a><button type="button" class="motion-button" data-motion-toggle data-pause="${escape(c.navigation.motionPause)}" data-play="${escape(c.navigation.motionPlay)}" hidden>${icon('pause', 'data-pause-icon')}${icon('play', 'data-play-icon hidden')}<span>${escape(c.navigation.motionPause)}</span></button></div>
</footer>
</body>
</html>`
}
