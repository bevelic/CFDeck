import { expect, it } from 'vitest'
import { partBytes, publicObjectUrl, sendParts, servingOrigin, type UploadPart } from './storage'

it('builds a separate HTTPS link and escapes object keys without changing their hierarchy', () => {
  expect(publicObjectUrl('https://cdn.example', '图/a b(1).png')).toBe('https://cdn.example/%E5%9B%BE/a%20b%281%29.png')
  expect(publicObjectUrl('https://cdn.example', 'folder/%2e%2e.png')).toBe('https://cdn.example/folder/%252e%252e.png')
  expect(publicObjectUrl('https://cdn.example', 'folder/../other')).toBeUndefined()
  expect(publicObjectUrl('https://user@cdn.example', 'asset')).toBeUndefined()
})

it('resumes after an interrupted part and advances only when the server returns an ETag', async () => {
  const file = new Blob([new Uint8Array(partBytes * 2 + 15)])
  const confirmed: UploadPart[] = []
  const requests: [number, number][] = []
  let paused = false
  const sender = async (number: number, block: Blob) => {
    requests.push([number, block.size])
    if (requests.length === 2) throw new Error('connection reset')
    return `"tag${number}"`
  }
  const untilPaused = () => paused
  expect(await sendParts(file, confirmed, sender, untilPaused, () => {paused = true})).toBe(false)
  paused = false
  await expect(sendParts(file, confirmed, sender, untilPaused, () => {})).rejects.toThrow('connection reset')
  expect(confirmed.map(part => part.number)).toEqual([1])
  expect(await sendParts(file, confirmed, sender, untilPaused, () => {})).toBe(true)
  expect(requests).toEqual([[1, partBytes], [2, partBytes], [2, partBytes], [3, 15]])
  expect(confirmed.map(part => part.etag)).toEqual(['"tag1"', '"tag2"', '"tag3"'])
})

it('only serves links when Cloudflare confirms public access, ownership and TLS', () => {
  const ready = {domain:'files.example.com', enabled:true, status:{ownership:'active', ssl:'active'}}
  expect(servingOrigin(ready)).toBe('https://files.example.com')
  expect(servingOrigin({...ready, enabled:false})).toBeUndefined()
  expect(servingOrigin({...ready, status:{ownership:'pending', ssl:'active'}})).toBeUndefined()
  expect(servingOrigin({...ready, status:{ownership:'active', ssl:'initializing'}})).toBeUndefined()
  expect(servingOrigin({...ready, domain:'files.example.com@attacker.example'})).toBeUndefined()
  expect(publicObjectUrl('example.com', 'file')).toBeUndefined()
})
