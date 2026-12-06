import { invoke, isTauri } from '@tauri-apps/api/core'
import { createContext, useContext, useEffect, useState, type PropsWithChildren } from 'react'
import { languageKey, preferredLanguage, translate, type Language } from '../model/locale'

type Translation = (key: string, values?: Record<string, string | number>) => string
const Locale = createContext<{ language: Language; setLanguage: (language: Language) => void; t: Translation }>({
  language: 'zh-CN', setLanguage: () => undefined, t: key => translate('zh-CN', key),
})

export function LanguageProvider({ children }: PropsWithChildren) {
  const [language, setLanguage] = useState(() => {
    try { return preferredLanguage(window.localStorage) }
    catch { return preferredLanguage() }
  })
  useEffect(() => {
    document.documentElement.lang = language
    if (isTauri()) void invoke('native_locale', {language}).catch(() => { /* 仍可切换工作区界面。 */ })
    try { window.localStorage.setItem(languageKey, language) }
    catch { /* 系统禁用存储时仍允许本次切换。 */ }
  }, [language])

  return <Locale.Provider value={{ language, setLanguage, t: (key, values) => translate(language, key, values) }}>{children}</Locale.Provider>
}

export function useLanguage() { return useContext(Locale) }

export function LanguageSelector() {
  const { language, setLanguage, t } = useLanguage()
  return <section className="panel">
    <div className="panel-head"><h2>{t('Interface language')}</h2></div>
    <p className="muted">{t('This preference applies to this device.')}</p>
    <label className="inline-label">
      <span className="sr-only">{t('Interface language')}</span>
      <select value={language} onChange={event => setLanguage(event.target.value === 'en' ? 'en' : 'zh-CN')}>
        <option value="zh-CN" lang="zh-CN">简体中文</option>
        <option value="en" lang="en">English</option>
      </select>
    </label>
  </section>
}
