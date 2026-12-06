import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { URL } from 'node:url'
import config from './config.mjs'
import { validateConfig } from './build.mjs'
import { renderPage } from './render.mjs'

const locales = { 'zh-CN': '', en: 'en/' }
const version = '2.3.4'
const zh = JSON.parse(await readFile(new URL('./content/zh-CN.json', import.meta.url), 'utf8'))
const en = JSON.parse(await readFile(new URL('./content/en.json', import.meta.url), 'utf8'))
const render = (status, locale, content) => renderPage({ config: { ...config, repository: 'bevelic/CFDeck', url: 'https://cfdeck.bevelic.dev', release: { status } }, content, locale, locales, version })

test('preview advertises the configured version without promising downloadable installers', () => {
  const html = render('preview', 'zh-CN', zh)
  assert.match(html, /v2\.3\.4/)
  assert.match(html, /github\.com\/bevelic\/CFDeck\/releases"/)
  assert.doesNotMatch(html, /\/releases\/download\//)
  assert.match(html, /src="\.\/assets\/[^"]+\.webp"/)
  assert.match(html, /href="\.\/en\/" lang="en"/)
})

test('published version links all four official package filenames and checksums', () => {
  const html = render('published', 'en', en)
  assert.match(html, /<html lang="en"/)
  assert.match(html, /rel="canonical" href="https:\/\/cfdeck\.bevelic\.dev\/en\//)
  assert.match(html, /href="\.\.\/" lang="zh-CN"/)
  assert.match(html, /src="\.\.\/assets\/[^"]+\.webp"/)
  const assets = [...html.matchAll(/\/releases\/download\/v2\.3\.4\/([^"]+)"/g)].map((match) => match[1]).sort()
  assert.deepEqual(assets, [
    'CFDeck-2.3.4-android-arm64-v8a.apk',
    'CFDeck-2.3.4-macos-arm64.dmg',
    'CFDeck-2.3.4-windows-x64.exe',
    'CFDeck-2.3.4-windows-x64.msi',
    'SHA256SUMS',
  ])
})

test('rejects invalid release targets and asset paths', () => {
  assert.throws(() => validateConfig(config, 'latest'), /version/u)
  assert.throws(() => validateConfig({ ...config, screens: [{ id: 'overview', image: '../overview.webp' }] }, version), /screen/u)
  assert.throws(() => validateConfig({ ...config, url: 'https://example.com/path' }, version), /HTTPS origin/u)
})
