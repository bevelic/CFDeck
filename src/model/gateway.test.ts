import { describe, expect, it } from 'vitest'
import { sampleGatewayLogs, summarizeGatewayLogs } from './gateway'

describe('gateway log sample', () => {
  it('does not count an unreported cache result as a miss or charge absent token data', () => {
    expect(summarizeGatewayLogs(sampleGatewayLogs.items)).toEqual({
      hitRate: 1 / 3, cacheCoverage: 3, tokens: 5752, tokenCoverage: 3,
    })
  })

  it('distinguishes unavailable metrics from reported zero', () => {
    expect(summarizeGatewayLogs([])).toEqual({ hitRate: null, cacheCoverage: 0, tokens: null, tokenCoverage: 0 })
    const one = { ...sampleGatewayLogs.items[0], cached: false, tokensIn: 0, tokensOut: 0 }
    expect(summarizeGatewayLogs([one])).toEqual({ hitRate: 0, cacheCoverage: 1, tokens: 0, tokenCoverage: 1 })
  })
})
