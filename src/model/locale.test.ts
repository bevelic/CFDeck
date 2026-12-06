import { expect, it } from 'vitest'
import { languageKey, preferredLanguage, translate } from './locale'

it('defaults to Chinese and restores an explicit English preference', () => {
  expect(preferredLanguage()).toBe('zh-CN')
  expect(preferredLanguage({ getItem: key => key === languageKey ? 'en' : null })).toBe('en')
  expect(preferredLanguage({ getItem: () => 'fr' })).toBe('zh-CN')
  expect(preferredLanguage({ getItem: () => { throw new Error('unavailable') } })).toBe('zh-CN')
})

it('keeps English and Chinese display strings separate without translating identifiers', () => {
  expect(translate('zh-CN', 'DNS records')).toBe('DNS 记录')
  expect(translate('en', 'DNS records')).toBe('DNS records')
  expect(translate('zh-CN', 'harbor.example')).toBe('harbor.example')
  expect(translate('zh-CN', 'constructor')).toBe('constructor')
  expect(translate('zh-CN', 'Simulated upload · {count} file(s)', { count: 3 })).toBe('模拟上传 · 3 个文件')
})
