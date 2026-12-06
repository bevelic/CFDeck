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
