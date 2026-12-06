import { expect, it } from 'vitest'
import { expiry, registrationExpiry } from './certificates'

it('keeps pending and invalid registrations unknown, and uses a whole-day countdown', () => {
  const now = Date.parse('2026-12-06T12:00:00Z')
  const expiresAt = '2026-12-08T00:00:00Z'
  expect(registrationExpiry({domainName:'example.test', status:'active', expiresAt}, now)).toMatchObject({expired:false, days:2})
  expect(registrationExpiry({domainName:'example.test', status:'pending', expiresAt}, now)).toBeUndefined()
  expect(expiry('invalid', now)).toBeUndefined()
  expect(expiry('2026-12-06T06:00:00Z', now)).toMatchObject({expired:true, days:0})
})
