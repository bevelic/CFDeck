import { expect, it } from 'vitest'
import { publicObjectUrl } from './storage'

it('builds a separate HTTPS link and escapes object keys without changing their hierarchy', () => {
  expect(publicObjectUrl('https://cdn.example', '图/a b(1).png')).toBe('https://cdn.example/%E5%9B%BE/a%20b%281%29.png')
  expect(publicObjectUrl('https://cdn.example', 'folder/%2e%2e.png')).toBe('https://cdn.example/folder/%252e%252e.png')
  expect(publicObjectUrl('https://cdn.example', 'folder/../other')).toBeUndefined()
  expect(publicObjectUrl('https://user@cdn.example', 'asset')).toBeUndefined()
})
