import { access, copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { fileURLToPath, URL } from 'node:url'
import path from 'node:path'
import { log } from 'node:console'
import { createHash } from 'node:crypto'
import process from 'node:process'
import config from './config.mjs'
import { renderPage } from './render.mjs'

const root = path.dirname(fileURLToPath(import.meta.url))
const output = path.join(root, '.output')
const languages = ['zh-CN', 'en']
const ids = /^[a-z][a-z0-9-]*$/u
const images = /^[a-z][a-z0-9-]*\.webp$/u

export function validateConfig(input, version) {
  let siteUrl
  try { siteUrl = new URL(input.url) } catch { throw new Error('Invalid site URL') }
  if (siteUrl.protocol !== 'https:' || siteUrl.origin !== input.url) throw new Error('Set site.url to an HTTPS origin without a trailing slash.')
  if (!/^[\w.-]+\/[\w.-]+$/u.test(input.repository) || !languages.includes(input.defaultLocale)) throw new Error('Invalid repository or default language.')
  if (!/^\d+\.\d+\.\d+(?:-[\w.-]+)?$/u.test(version) || !['preview', 'published'].includes(input.release.status)) throw new Error('Invalid release version or status.')
  if (!Array.isArray(input.screens) || !input.screens.length) throw new Error('At least one screen is required.')
  const used = new Set()
  for (const screen of input.screens) {
    if (!ids.test(screen.id) || !images.test(screen.image) || used.has(screen.id)) throw new Error(`Invalid or duplicate screen: ${screen.id}`)
    used.add(screen.id)
  }
  const platformIds = new Set(['macos', 'windows', 'android'])
  const packageNames = new Set()
  for (const { id, packages } of input.platforms) {
    if (!platformIds.delete(id) || !packages.length) throw new Error(`Invalid or duplicate platform: ${id}`)
    for (const { type, suffix } of packages) {
      if (!/^(DMG|MSI|EXE|APK)$/u.test(type) || !/^[a-z][a-z0-9-]+\.(dmg|msi|exe|apk)$/u.test(suffix) || !suffix.endsWith(`.${type.toLowerCase()}`) || packageNames.has(suffix)) throw new Error(`Invalid or duplicate asset: ${suffix}`)
      packageNames.add(suffix)
    }
  }
  if (platformIds.size) throw new Error('Include macOS, Windows and Android in site.platforms.')
}

function matchContent(reference, candidate, key = 'content') {
  if (typeof reference === 'string') {
    if (typeof candidate !== 'string' || !candidate.trim()) throw new Error(`Missing translation: ${key}`)
    return
  }
  if (typeof candidate !== 'object' || candidate === null) throw new Error(`Missing translations: ${key}`)
  for (const field of Object.keys(reference)) matchContent(reference[field], candidate[field], `${key}.${field}`)
}

export async function build() {
  const readJSON = async (...parts) => JSON.parse(await readFile(path.join(root, ...parts), 'utf8'))
  const version = config.release.version ?? (await readJSON('..', 'package.json')).version
  validateConfig(config, version)
  const entries = await Promise.all(languages.map(async (locale) => [locale, await readJSON('content', `${locale}.json`)]))
  const content = Object.fromEntries(entries)
  matchContent(content['zh-CN'], content.en, 'en')
  matchContent(content.en, content['zh-CN'], 'zh-CN')
  for (const [locale, localized] of entries) {
    for (const { id } of config.screens) {
      matchContent({ label: '', note: '', alt: '' }, localized.showcase.screens[id], `${locale}.showcase.screens.${id}`)
    }
  }
  const locales = Object.fromEntries(languages.map((locale) => [locale, locale === config.defaultLocale ? '' : `${locale}/`]))
  const assetNames = [...new Set(['site.css', 'site.js', 'mark.png', ...config.screens.map(({ image }) => image)])]
  await Promise.all(assetNames.map((name) => access(path.join(root, 'assets', name))))
  // 样式变更后让浏览器请求新版本，避免 Pages 缓存旧排版。
  const stylesheet = await readFile(path.join(root, 'assets', 'site.css'))
  const cssVersion = createHash('sha256').update(stylesheet).digest('hex').slice(0, 12)
  // Only publish the generated HTML and the explicit asset list. Source, docs and config stay outside Pages.
  await rm(output, { recursive: true, force: true })
  await mkdir(path.join(output, 'assets'), { recursive: true })
  await Promise.all(assetNames.map((name) => copyFile(path.join(root, 'assets', name), path.join(output, 'assets', name))))
  for (const [locale, route] of Object.entries(locales)) {
    const target = path.join(output, route)
    await mkdir(target, { recursive: true })
    await writeFile(path.join(target, 'index.html'), renderPage({ config, content: content[locale], locale, locales, version, cssVersion }))
  }
  const urls = Object.values(locales).map((route) => `<url><loc>${config.url}/${route}</loc></url>`).join('')
  await writeFile(path.join(output, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls}</urlset>\n`)
  await writeFile(path.join(output, 'robots.txt'), `User-agent: *\nAllow: /\nSitemap: ${config.url}/sitemap.xml\n`)
  log(`Pages built: v${version} (${config.release.status}) · ${languages.join(' / ')}\n${output}`)
}

if (fileURLToPath(import.meta.url) === path.resolve(process.argv[1] ?? '')) await build()
