import { invoke } from '@tauri-apps/api/core'

export type Redirect = {
  source_url: string
  target_url: string
  status_code: number
  include_subdomains: boolean
  subpath_matching: boolean
  preserve_path_suffix: boolean
  preserve_query_string: boolean
}

export type RedirectList = {
  id: string
  name: string
  description?: string
  numItems: number
  numReferencingFilters: number
}

export type RedirectItem = {id: string; redirect: Redirect; comment?: string | null}
export type RedirectRule = {id: string; description?: string | null; enabled?: boolean | null; revision?: string | null; list: string; editable: boolean}
export type RedirectItems = {items: RedirectItem[]; cursor: string | null}
export type Change =
  | {operation:'createList'; name:string; description:string}
  | {operation:'describe'; list:string; expected:string|null; description:string}
  | {operation:'detachRule'; list:string; id:string; revision:string}
  | {operation:'add'; list:string; redirect:Redirect; comment?:string}
  | {operation:'remove'; list:string; item:string}
  | {operation:'previewEdit'; list:string; item:string; previous:Redirect; previousComment:string|null; redirect:Redirect; comment:string}
  | {operation:'commitEdit'; list:string; item:string; revision:string; redirect:Redirect; comment:string}
  | {operation:'deleteList'; list:string; name:string}
  | {operation:'attachRule'; list:string}
  | {operation:'ruleAccess'; list:string; id:string; revision:string; enabled:boolean}
export type EditVerification = {list:string;hash:string}
type ChangeResult =
  | {state:'editPreview';result:{revision:string;count:number}}
  | {state:'editQueued';result:{operation:string;verification:EditVerification}}
  | {state:'created'; result:RedirectList} | {state:'queued'; result:string} | {state:'deleted'|'updated'} | {state:'rulesUpdated'}

export const redirectsApi = {
  lists: (id: string) => invoke<RedirectList[]>('cf_redirect_lists', {id}),
  items: (id: string, list: string, cursor?: string) => invoke<RedirectItems>('cf_redirect_items', {id, list, cursor}),
  rules: (id: string) => invoke<RedirectRule[]>('cf_redirect_rules', {id}),
  change: (id: string, change: Change) => invoke<ChangeResult>('cf_redirect_change', {id, change}),
  status: (id: string, operation: string, verification?:EditVerification) => invoke<{status:string}>('cf_redirect_status', {id, operation, verification:verification??null}),
}

export type DemoRedirects = {
  lists: RedirectList[]
  entries: Record<string, RedirectItem[]>
  rules: RedirectRule[]
}

export function freshRedirectDemo(): DemoRedirects {
  return {
    lists: [{id:'old_routes', name:'old_routes', description:'', numItems:1, numReferencingFilters:1}],
    entries: {old_routes:[{id:'migration', redirect:{source_url:'old.harbor.example/docs', target_url:'https://harbor.example/docs', status_code:301, include_subdomains:false, subpath_matching:false, preserve_path_suffix:true, preserve_query_string:false}}]},
    rules: [{id:'sample_rule', enabled:true, revision:'1', list:'old_routes', editable:true}],
  }
}

export function changeRedirectDemo(demo: DemoRedirects, change: Change): DemoRedirects {
  if (change.operation === 'createList') {
    if (!/^[a-zA-Z0-9_]{1,50}$/.test(change.name)) throw new Error('Use 1–50 letters, numbers or underscores for the list name.')
    if (demo.lists.some(list => list.name === change.name)) throw new Error('The resource changed or already exists.')
    return {...demo, lists:[...demo.lists, {id:crypto.randomUUID(), name:change.name, description:change.description, numItems:0, numReferencingFilters:0}]}
  }
  const target = demo.lists.find(item => item.id === change.list)
  if (!target) throw new Error('Select a Bulk Redirect list.')
  if (change.operation === 'attachRule') {
    if (demo.rules.some(rule => rule.list === target.name)) throw new Error('The resource changed or already exists.')
    return {...demo, lists:demo.lists.map(list => list.id === target.id ? {...list, numReferencingFilters:1} : list),
      rules:[...demo.rules, {id:crypto.randomUUID(), description:'CFDeck: ' + target.name, enabled:true, revision:'1', list:target.name, editable:true}]}
  }
  if (change.operation === 'describe') {
    return {...demo,lists:demo.lists.map(list=>list.id === target.id ? {...list,description:change.description} : list)}
  }
  if (change.operation === 'detachRule') {
    const rule = demo.rules.find(rule=>rule.id === change.id && rule.list === target.name && rule.editable)
    if (!rule || rule.revision !== change.revision) throw new Error('The resource changed or already exists.')
    return {...demo,rules:demo.rules.filter(item=>item.id !== rule.id),lists:demo.lists.map(list=>list.id === target.id ? {...list,numReferencingFilters:Math.max(0,list.numReferencingFilters-1)} : list)}
  }
  if (change.operation === 'ruleAccess') {
    const rule = demo.rules.find(rule => rule.id === change.id && rule.list === target.name && rule.editable)
    if (!rule || rule.revision !== change.revision) throw new Error('The resource changed or already exists.')
    return {...demo, rules:demo.rules.map(item => item.id === rule.id ? {...item, enabled:change.enabled, revision:crypto.randomUUID()} : item)}
  }
  if (change.operation === 'deleteList') {
    if (target.numItems || target.numReferencingFilters || target.name !== change.name) throw new Error('Only empty, unused redirect lists can be deleted here.')
    return {...demo, lists:demo.lists.filter(list => list.id !== target.id)}
  }
  const current = demo.entries[target.id] ?? []
  if (change.operation==='previewEdit') return demo
  const entries = change.operation==='commitEdit' ? current.map(item=>item.id===change.item?{...item,redirect:change.redirect,comment:change.comment}:item)
    : change.operation === 'add' ? [...current, {id:crypto.randomUUID(), redirect:change.redirect, comment:change.comment}]
    : current.filter(item => item.id !== change.item)
  return {...demo, lists:demo.lists.map(list => list.id === target.id ? {...list, numItems:entries.length} : list),
    entries:{...demo.entries, [target.id]:entries}}
}
