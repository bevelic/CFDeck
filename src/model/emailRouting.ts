import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

export type EmailAction = { type: string; value?: string[] }
export type EmailRule = {
  id?: string | null
  name?: string | null
  enabled?: boolean | null
  source?: string | null
  priority?: number | null
  actions: EmailAction[]
  matchers: { type: string; field?: string; value?: string }[]
}
type Address = { id: string; email: string; verified: string | null }
type RouteStatus = { enabled: boolean; status?: string | null }
type ProviderResult<T> = { Ok: T } | { Err: { message: string; kind: string } }
export type EmailRoutingData = {
  status: ProviderResult<RouteStatus>
  rules: ProviderResult<ListPage<EmailRule>>
  catch_all: ProviderResult<EmailRule>
  addresses: ProviderResult<ListPage<Address>>
}
export type EmailChange =
  | { operation: 'createAlias'; alias: string; destinationId: string; named?: boolean }
  | { operation: 'updateRule'; expected: EmailRule; enabled: boolean; destinationId: string | null }
  | { operation: 'deleteRule'; expected: EmailRule }
  | { operation: 'catchAll'; expected: EmailRule; enabled: boolean; destinationId: string | null }
export function canEditForwardingRule(rule: EmailRule, zone: string) {
  const [matcher] = rule.matchers
  const [action] = rule.actions
  const [local, domain, ...extra] = (matcher?.value ?? '').split('@')
  return !!rule.id && (!rule.source || rule.source === 'api') && typeof rule.enabled === 'boolean'
    && rule.matchers.length === 1 && matcher.type === 'literal' && matcher.field === 'to'
    && extra.length === 0 && domain?.toLowerCase() === zone.toLowerCase()
    && local.length <= 64 && local.split('.').every(part=>/^[a-z0-9_+-]+$/i.test(part))
    && rule.actions.length === 1 && action.type === 'forward' && action.value?.length === 1
}
export type DemoMail = Record<string, { rules: EmailRule[]; catchAll: EmailRule }>

export const emailApi = {
  load: (id: string, zone: string, rulesPage: number, addressesPage: number) =>
    invoke<EmailRoutingData>('cf_email_routing', {id, zone, rulesPage, addressesPage}),
  addAddress: (id: string, zone: string, email: string) =>
    invoke<Address>('cf_email_add_address', {id, zone, email}),
  change: (id: string, zone: string, change: EmailChange) =>
    invoke<EmailRule>('cf_email_change', {id, zone, change}),
}

export function newAlias(domain: string, value: string) {
  const prefix = value.toLowerCase().replace(/[^a-z0-9-]/g, '').slice(0, 24).replace(/^-+|-+$/g, '') || 'alias'
  return `${prefix}.${crypto.randomUUID().replace(/-/g, '').slice(0, 10)}@${domain}`
}

const sampleAddress: Address = { id:'demo-recipient', email:'inbox@example.net', verified:'2026-01-01T00:00:00Z' }
const defaultCatchAll: EmailRule = {id:'catch-all', enabled:false, actions:[{type:'drop'}], matchers:[{type:'all'}]}
const demoWorker: EmailRule = {
  id:'demo-worker', enabled:true, actions:[{type:'worker', value:['mail-notifier']}],
  matchers:[{type:'literal', field:'to', value:'alerts@harbor.example'}],
}

export function demoMailData(state: DemoMail, zone: string): EmailRoutingData {
  const item = state[zone]
  return {
    status: {Ok:{ enabled:true, status:'ready' }},
    rules: {Ok:{ items:item?.rules ?? (zone === 'harbor' ? [demoWorker] : []), totalPages:1 }},
    catch_all: {Ok:item?.catchAll ?? defaultCatchAll},
    addresses: {Ok:{ items:[sampleAddress], totalPages:1 }},
  }
}

export function changeDemoMail(state: DemoMail, zone: string, change: EmailChange): DemoMail {
  const prior = state[zone] ?? { rules:zone === 'harbor' ? [demoWorker] : [], catchAll:defaultCatchAll }
  if (change.operation === 'createAlias') {
    const rule: EmailRule = {
      id: crypto.randomUUID(), enabled:true, actions:[{type:'forward', value:[sampleAddress.email]}],
      matchers:[{type:'literal', field:'to', value:change.alias}],
    }
    return {...state, [zone]:{...prior, rules:[rule, ...prior.rules]}}
  }
  if (change.operation === 'deleteRule') {
    return {...state,[zone]:{...prior,rules:prior.rules.filter(rule=>rule.id !== change.expected.id)}}
  }
  if (change.operation === 'updateRule') {
    return {...state,[zone]:{...prior,rules:prior.rules.map(rule=>rule.id !== change.expected.id ? rule : {
      ...rule, enabled:change.enabled, actions:change.destinationId ? [{type:'forward',value:[sampleAddress.email]}] : rule.actions,
    })}}
  }
  return {...state, [zone]:{...prior, catchAll:{...prior.catchAll, enabled:change.enabled,
    actions:change.destinationId ? [{type:'forward', value:[sampleAddress.email]}] : [{type:'drop'}]}}}
}
