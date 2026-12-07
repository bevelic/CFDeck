import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

export type Gateway = { id: string; collectLogs: boolean | null; rateLimitingLimit: number | null; rateLimitingInterval: number | null
  rateLimitingTechnique?: string | null; cacheTtl?: number | null; cacheInvalidateOnUpdate?: boolean | null
  retryMaxAttempts?: number | null; retryDelay?: number | null; retryBackoff?: string | null
}
export type GatewayAnalytics = { requests: number; hitRate: number | null; tokens: number | null }
export type GatewayLog = {
  id: string; createdAt: string; provider: string | null; model: string | null; statusCode: number | null
  cached: boolean | null; tokensIn: number | null; tokensOut: number | null; duration: number | null; step: number | null
}
type Logs = ListPage<GatewayLog> & { truncated: boolean | null }
export type RouteDeployment = {versionId:string;deploymentId?:string|null;createdAt?:string|null}
type RouteVersion = {versionId:string;active:boolean|null;isValid:boolean|null;createdAt:string|null}
export type HistoryKind = 'versions'|'deployments'
type History = {kind:'versions';items:RouteVersion[]}|{kind:'deployments';items:RouteDeployment[]}
type Route = { id: string; name: string; deployment: RouteDeployment | null; elements: {
  id?:string|null; type: string; outputs: { fallback: { elementId: string } | null }; properties: { provider: string | null; model: string | null } | null
}[] }

export type AnalyticsRange = 'today' | 'last7Days' | 'last30Days'

export const gatewayApi = {
  list: (id: string, page: number) => invoke<ListPage<Gateway>>('cf_gateways', { id, page }),
  analytics: (id: string, gateway: string, range: AnalyticsRange = 'today') => invoke<GatewayAnalytics | null>('cf_gateway_analytics', { id, gateway, range }),
  logs: (id: string, gateway: string, page: number) => invoke<Logs>('cf_gateway_logs', { id, gateway, page }),
  history: (id:string,gateway:string,route:string,kind:HistoryKind,page:number) => invoke<History>('cf_gateway_history',{id,gateway,route,kind,page}),
  routes: (id: string, gateway: string, page: number) => invoke<ListPage<Route>>('cf_gateway_routes', { id, gateway, page }),
}

export function summarizeGatewayLogs(logs: GatewayLog[]) {
  let hits = 0, cacheCoverage = 0, tokens = 0, tokenCoverage = 0
  for (const item of logs) {
    if (item.cached !== null) { cacheCoverage++; if (item.cached) hits++ }
    // 只统计输入和输出都明确返回的记录，避免把缺失字段解释成零。
    if (item.tokensIn !== null && item.tokensOut !== null) { tokenCoverage++; tokens += item.tokensIn + item.tokensOut }
  }
  return {
    hitRate: cacheCoverage ? hits / cacheCoverage : null, cacheCoverage,
    tokens: tokenCoverage ? tokens : null, tokenCoverage,
  }
}

export const sampleGateways: ListPage<Gateway> = { items: [
  { id: 'harbor-ai', collectLogs: true, rateLimitingLimit: 80, rateLimitingInterval: 60, rateLimitingTechnique:'fixed', cacheTtl:300, cacheInvalidateOnUpdate:true, retryMaxAttempts:2, retryDelay:500, retryBackoff:'exponential' },
  { id: 'private-tests', collectLogs: false, rateLimitingLimit: null, rateLimitingInterval: null },
], totalPages: 1 }
export const sampleGatewayAnalytics = { requests: 3181, hitRate: .724, tokens: 84200 }

const example = { createdAt: new Date().toISOString(), tokensOut: 835, cached: false, duration: 864, step: null, statusCode: 200 }
export const sampleGatewayLogs: Logs = { items: [
  { ...example, id: 'sample-1', provider: 'openai', model: 'gpt-4o-mini', cached: true, tokensIn: 1604, duration: 25 },
  { ...example, id: 'sample-2', provider: 'anthropic', model: 'claude-sonnet', statusCode: 429, tokensIn: null, tokensOut: null, step: 0, duration: 81 },
  { ...example, id: 'sample-3', provider: 'google-ai-studio', model: 'gemini-flash', tokensIn: 840, step: 1 },
  { ...example, id: 'sample-4', provider: 'deepseek', model: 'deepseek-chat', cached: null, tokensIn: 803 },
], totalPages: 1, truncated: false }
export const sampleGatewayRoutes: ListPage<Route> = { totalPages: 1, items: [{
  id: 'route-chat', name: 'chat-with-fallback', deployment: { versionId: 'sample-v4' }, elements: [
    { id:'sonnet', type: 'model', outputs: { fallback: { elementId: 'studio' } }, properties: { provider: 'anthropic', model: 'claude-sonnet' } },
    { id:'studio', type: 'model', outputs: { fallback: null }, properties: { provider: 'google-ai-studio', model: 'gemini-flash' } },
  ],
}] }
