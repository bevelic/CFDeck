import { useRef, type PropsWithChildren } from 'react'
import { androidNative, swipeDirection, tap } from '../model/android'

export function SwipeRow({ className, children, onLeft, onRight }: PropsWithChildren<{
  className: string; onLeft?: () => void; onRight?: () => void
}>) {
  const start = useRef<{ id: number; x: number; y: number; t: number } | undefined>(undefined)
  const lastSwipe = useRef(0)
  const enabled = androidNative() && Boolean(onLeft || onRight)

  return <div className={enabled ? className + ' swipe-row' : className}
    onPointerDown={enabled ? event => {
      if (!event.isPrimary || event.pointerType !== 'touch' || (event.target instanceof Element &&
        event.target.closest('button, a, input, textarea, select, [role="button"]'))) return
      start.current = { id: event.pointerId, x: event.clientX, y: event.clientY, t: performance.now() }
    } : undefined}
    onPointerCancel={() => { start.current = undefined }}
    onClickCapture={event => {
      // 滑动不应同时触发按钮或其它点击。
      if (lastSwipe.current && performance.now() - lastSwipe.current < 350) {
        event.preventDefault(); event.stopPropagation()
      }
    }}
    onPointerUp={enabled ? event => {
      const contact = start.current
      start.current = undefined
      if (!contact || contact.id !== event.pointerId) return
      const direction = swipeDirection(event.clientX - contact.x, event.clientY - contact.y, performance.now() - contact.t)
      const action = direction === 'left' ? onLeft : direction === 'right' ? onRight : undefined
      if (!action) return
      lastSwipe.current = performance.now()
      tap()
      action()
    } : undefined}>{children}</div>
}
