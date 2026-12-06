import { expect, it } from 'vitest'
import { changeRedirectDemo, freshRedirectDemo } from './redirects'

it('requires an unused, empty list before deletion and keeps the fixture isolated', () => {
  const demo = freshRedirectDemo()
  const bound = demo.lists[0]
  expect(() => changeRedirectDemo(demo, {operation:'deleteList', list:bound.id, name:bound.name})).toThrow()
  const created = changeRedirectDemo(demo, {operation:'createList', name:'test_routes', description:''})
  const empty = created.lists[1]
  const populated = changeRedirectDemo(created, {operation:'add', list:empty.id, redirect:demo.entries[bound.id][0].redirect})
  expect(populated.lists[1].numItems).toBe(1)
  expect(() => changeRedirectDemo(populated, {operation:'deleteList', list:empty.id, name:empty.name})).toThrow()
  expect(changeRedirectDemo(created, {operation:'deleteList', list:empty.id, name:empty.name}).lists).toEqual(demo.lists)
})

it('binds a new list without changing existing rules, and refuses stale toggle requests', () => {
  const base = freshRedirectDemo()
  const created = changeRedirectDemo(base, {operation:'createList', name:'more_routes', description:''})
  const list = created.lists[1]
  const attached = changeRedirectDemo(created, {operation:'attachRule', list:list.id})
  expect(attached.rules[0]).toEqual(base.rules[0])
  const added = attached.rules[1]
  const pause = {operation:'ruleAccess', list:list.id, id:added.id, revision:added.revision!, enabled:false} as const
  const paused = changeRedirectDemo(attached, pause)
  expect(paused.rules[1].enabled).toBe(false)
  expect(() => changeRedirectDemo(paused, pause)).toThrow('already exists')
  expect(paused.lists[1].numReferencingFilters).toBe(1)
})
