/* global document, window, IntersectionObserver */
const root = document.documentElement
const tablist = document.querySelector('[data-showcase-tabs]')
const tabs = Array.from(tablist.querySelectorAll('[data-showcase-tab]'))
const panels = Array.from(document.querySelectorAll('[data-showcase-panel]'))
const motion = window.matchMedia('(prefers-reduced-motion: reduce)')
const toggle = document.querySelector('[data-motion-toggle]')
let explicitlyPaused
try { explicitlyPaused = window.localStorage.getItem('cfdeck-site-motion') === 'off' } catch { explicitlyPaused = false }

tablist.setAttribute('role', 'tablist')

function selectTab(index, focus = false) {
  tabs.forEach((tab, i) => {
    const selected = i === index
    tab.setAttribute('aria-selected', String(selected))
    tab.tabIndex = selected ? 0 : -1
    panels[i].hidden = !selected
    panels[i].classList.toggle('is-changing', selected && focus)
  })
  if (focus) tabs[index].focus({ preventScroll: true })
}

tabs.forEach((tab, index) => {
  const id = tab.dataset.showcaseTab
  tab.id = `demo-tab-${id}`
  tab.setAttribute('role', 'tab')
  tab.setAttribute('aria-controls', panels[index].id)
  panels[index].setAttribute('role', 'tabpanel')
  panels[index].setAttribute('aria-labelledby', tab.id)
  panels[index].tabIndex = 0
  tab.addEventListener('click', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
    event.preventDefault()
    selectTab(index, true)
  })
  tab.addEventListener('keydown', (event) => {
    const next = { ArrowLeft: (index + tabs.length - 1) % tabs.length, ArrowRight: (index + 1) % tabs.length, Home: 0, End: tabs.length - 1, ' ': index }[event.key]
    if (next === undefined) return
    event.preventDefault()
    selectTab(next, true)
  })
})
selectTab(0)

const reveals = Array.from(document.querySelectorAll('[data-reveal]'))
let observer

function setMotion() {
  const disabled = motion.matches || explicitlyPaused
  root.dataset.motion = disabled ? 'off' : 'ready'
  toggle.hidden = motion.matches
  toggle.querySelector('span').textContent = disabled ? toggle.dataset.play : toggle.dataset.pause
  toggle.querySelector('[data-pause-icon]').toggleAttribute('hidden', disabled)
  toggle.querySelector('[data-play-icon]').toggleAttribute('hidden', !disabled)

  observer?.disconnect()
  reveals.forEach((element) => element.classList.remove('will-enter'))
  if (disabled || typeof IntersectionObserver !== 'function') return

  // 渐入只对视窗之外的元素生效；打开锚点或关闭动效时，正文保持可见。
  observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue
      entry.target.classList.remove('will-enter')
      observer.unobserve(entry.target)
    }
  }, { threshold: 0.12 })
  for (const element of reveals) {
    if (element.getBoundingClientRect().top <= window.innerHeight) continue
    element.classList.add('will-enter')
    observer.observe(element)
  }
}

toggle.addEventListener('click', () => {
  explicitlyPaused = !explicitlyPaused
  try { window.localStorage.setItem('cfdeck-site-motion', explicitlyPaused ? 'off' : 'on') } catch { /* Current page still honors the control. */ }
  setMotion()
})
motion.addEventListener('change', setMotion)
setMotion()

const lightbox = document.querySelector('[data-lightbox]')
const largeImage = lightbox.querySelector('img')
if (typeof lightbox.showModal === 'function') {
  document.querySelectorAll('[data-expand]').forEach((link) => {
    link.addEventListener('click', (event) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
      event.preventDefault()
      largeImage.alt = link.querySelector('img').alt
      largeImage.src = link.href
      lightbox.showModal()
    })
  })
  lightbox.addEventListener('click', (event) => {
    if (event.target === lightbox) lightbox.close()
  })
}
