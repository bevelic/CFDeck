import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

type Outcome<T> = {Ok:T}|{Err:{message:string}}
export type Tunnel = {id:string;name:string;status:string|null;configSrc:string|null}
type EdgeLink = {id:string|null;coloName:string|null;openedAt?:string|null}
export type Connector = {id:string|null;version:string|null;runAt:string|null;connections:EdgeLink[]|null;arch?:string|null;configVersion?:number|null}
type Mapping = {hostname:string;path:string|null;service:string|null}
export type TunnelDetail = {connectors:Outcome<Connector[]>;ingress:Outcome<Mapping[]>}
export type TunnelBinding = {hostname:string;zone:string;target:string;ingressConfirmed:boolean|null;
  state:{state:'missing'|'conflict'}|{state:'bound';id:string;proxied:boolean|null;revision:string|null}}
export type BindingChange = {operation:'create';allowWithoutIngress:boolean}|{operation:'enableProxy'|'remove';record:string;revision:string}
export type AccessApp = {id:string;name:string|null;domain:string|null;type:string|null;selfHostedDomains:string[]|null;destinations?:{type:string;uri:string|null;hostname:string|null;cidr:string|null;worker_id:string|null}[]|null}
export type AccessPolicy = {id:string|null;name:string|null;decision:string|null;precedence:number|null}

export type TunnelDeletePreview = {
  confirmation: string|null; checkedAt: number; account: string
  impact: {name:string;status:string|null;configSource:string|null;connectors:number|null;cidrRoutes:boolean|null;hostnameRoutes:boolean|null;publicHostnames:string[]|null;dnsAliases:string[];dnsPartial:boolean;accessCandidates:string[];accessPartial:boolean}
}
export type IngressChange =
  | {operation:'add';hostname:string;service:string}
  | {operation:'changeOrigin';index:number;service:string}
  | {operation:'remove';index:number}
export type IngressRows = {revision:number;rows:{index:number;hostname:string;path:string|null;service:string|null}[]}
export type PrivateRoute = {id:string;network:string|null;hostname:string|null;virtualNetworkId:string|null;comment:string|null}
export type RouteKind = 'cidr' | 'hostname'
export type RouteChange =
  | {operation:'add';kind:RouteKind;target:string;virtualNetwork:string|null}
  | {operation:'remove';kind:RouteKind;route:string;expectedTarget:string;expectedNetwork:string|null}
  | {operation:'edit';kind:RouteKind;route:string;expectedTarget:string;expectedNetwork:string|null;expectedComment:string|null;target:string;virtualNetwork:string|null;comment:string;destinationTunnel:string|null}
export type PrivateRoutes = {cidr:ListPage<PrivateRoute>;hostnames:ListPage<PrivateRoute>}
export type VirtualNetwork = {id:string;name:string;comment:string;isDefaultNetwork:boolean}
export type NetworkChange =
  | {operation:'create';name:string;comment:string}
  | {operation:'edit';expected:VirtualNetwork;name:string;comment:string}
  | {operation:'makeDefault';expected:VirtualNetwork;formerDefault:string}
  | {operation:'remove';expected:VirtualNetwork}

type AppDetail = {sessionDuration:string|null;allowedIdps:string[]|null;autoRedirectToIdentity:boolean|null;enableBindingCookie:boolean|null;appLauncherVisible:boolean|null}
export type PolicyRules = Record<'include'|'require'|'exclude',{kind:string;values:string[]}[]|null>
export type ReusablePolicy = {id:string;name:string;decision:string;appCount:number|null}
export type PolicySnapshot = {fingerprint:string;policy:ReusablePolicy;conditions:PolicyRules}
export type Condition = {kind:string;value:string}
export type Conditions = Record<keyof PolicyRules,Condition[]>
export type PolicyChange =
  | {operation:'create';name:string;decision:string;conditions:Conditions}
  | {operation:'edit';policy:string;fingerprint:string;name:string;decision:string;conditions:Conditions|null}
  | {operation:'remove';policy:string;fingerprint:string}
export type PolicyPosition = {id:string;name:string;precedence:number}
export type ScopedPolicyReview = {appName:string;fingerprint:string;order:PolicyPosition[];current:{policy:{id:string;name:string;decision:string;precedence:number};conditions:PolicyRules;editable:boolean}|null}
export type ScopedPolicyChange =
  | {operation:'create';fingerprint:string;name:string;decision:string;conditions:Conditions;precedence:number}
  | {operation:'edit';policy:string;fingerprint:string;name:string;decision:string;conditions:Conditions|null;precedence:number}
  | {operation:'remove';policy:string;fingerprint:string;confirmedName:string}
export type PolicyLink = {id:string;name:string;reusable:boolean}
export type ManagedAccessApp = {fingerprint:string;name:string;sessionDuration:string;publicHosts:string[]|null;policies:PolicyLink[];canReplaceLinks:boolean}
export type AccessAppInput = {name:string;sessionHours:number|null;hosts:string[]|null;reusablePolicies:string[]|null}
export type AccessAppChange =
  | {operation:'create';input:AccessAppInput}
  | {operation:'edit';app:string;fingerprint:string;input:AccessAppInput}
  | {operation:'remove';app:string;fingerprint:string;confirmedName:string}
export const trustApi = {
  tunnels: (id:string,page:number, name?:string, status?:string, tunnel?:string) => invoke<ListPage<Tunnel>>('cf_tunnels',{id,page,name:name || null,status:status || null,tunnel:tunnel??null}),
  tunnel: (id:string,tunnel:string) => invoke<TunnelDetail>('cf_tunnel_detail',{id,tunnel}),
  connector: (id:string,tunnel:string,connector:string) => invoke<Connector>('cf_tunnel_connector',{id,tunnel,connector}),
  binding: (id:string,tunnel:string,zone:string,hostname:string) => invoke<TunnelBinding>('cf_tunnel_dns_binding',{id,tunnel,zone,hostname}),
  changeBinding: (id:string,tunnel:string,zone:string,hostname:string,change:BindingChange) => invoke<void>('cf_tunnel_dns_binding_change',{id,tunnel,zone,hostname,change}),
  disconnect: (id:string,tunnel:string,connector:string,expectedRunAt:string|null) => invoke<void>('cf_tunnel_disconnect',{id,tunnel,connector,expectedRunAt}),
  deploymentToken: (id:string,tunnel:string) => invoke<string>('cf_tunnel_deployment_token',{id,tunnel}),
  rotateToken: (id:string,tunnel:string,expectedName:string) => invoke<string>('cf_tunnel_rotate_token',{id,tunnel,expectedName}),
  previewDelete: (id:string,tunnel:string) => invoke<TunnelDeletePreview>('cf_tunnel_delete_preview',{id,tunnel}),
  delete: (id:string,tunnel:string,confirmation:string,acknowledge:boolean) => invoke<void>('cf_tunnel_delete',{id,tunnel,confirmation,acknowledge}),
  deleted: (id:string,tunnel:string) => invoke<boolean>('cf_tunnel_deleted',{id,tunnel}),
  create: (id:string,name:string) => invoke<Tunnel>('cf_tunnel_create',{id,name}),
  rename: (id:string,tunnel:string,previous:string,name:string) => invoke<Tunnel>('cf_tunnel_rename',{id,tunnel,previous,name}),
  ingress: (id:string,tunnel:string) => invoke<IngressRows>('cf_tunnel_editable_ingress',{id,tunnel}),
  changeIngress: (id:string,tunnel:string,revision:number,change:IngressChange) => invoke<void>('cf_tunnel_change_ingress',{id,tunnel,revision,change}),
  privateRoutes: (id:string,tunnel:string,page:number) => invoke<PrivateRoutes>('cf_tunnel_private_routes',{id,tunnel,page}),
  changeRoute: (id:string,tunnel:string,change:RouteChange) => invoke<void>('cf_tunnel_route_change',{id,tunnel,change}),
  virtualNetworks: (id:string,page:number,defaultOnly=false) => invoke<ListPage<VirtualNetwork>>('cf_virtual_networks',{id,page,defaultOnly}),
  changeNetwork: (id:string,change:NetworkChange) => invoke<void>('cf_virtual_network_change',{id,change}),
  apps: (id:string,page:number) => invoke<ListPage<AccessApp>>('cf_access_apps',{id,page}),
  app: (id:string,app:string) => invoke<AppDetail>('cf_access_app_detail',{id,app}),
  policy: (id:string,app:string,policy:string) => invoke<PolicyRules>('cf_access_policy_detail',{id,app,policy}),
  policies: (id:string,app:string,page:number) => invoke<ListPage<AccessPolicy>>('cf_access_policies',{id,app,page}),
  reusablePolicies: (id:string,page:number) => invoke<ListPage<ReusablePolicy>>('cf_reusable_access_policies',{id,page}),
  reusablePolicy: (id:string,policy:string) => invoke<PolicySnapshot>('cf_reusable_access_policy',{id,policy}),
  changeReusablePolicy: (id:string,change:PolicyChange) => invoke<void>('cf_reusable_access_policy_change',{id,change}),
  scopedPolicy: (id:string,app:string,policy:string|null) => invoke<ScopedPolicyReview>('cf_scoped_access_policy',{id,app,policy}),
  changeScopedPolicy:(id:string,app:string,change:ScopedPolicyChange) => invoke<void>('cf_scoped_access_policy_change',{id,app,change}),
  managedApp: (id:string,app:string,deletePreview:boolean) => invoke<ManagedAccessApp>('cf_managed_access_app',{id,app,deletePreview}),
  changeAccessApp: (id:string,change:AccessAppChange) => invoke<void>('cf_managed_access_app_change',{id,change}),
}

export const sampleTunnels: ListPage<Tunnel> = {totalPages:1,items:[
  {id:'shared',name:'harbor-origin',status:'degraded',configSrc:'cloudflare'},
  {id:'local',name:'homelab',status:'healthy',configSrc:'local'},
]}
export function sampleTunnel(id:string): TunnelDetail {
  return {
    connectors:{Ok:[{id:'example-connector',version:'2026.10.1',runAt:null,
      connections:[{id:'c1',coloName:'SJC'},{id:'c2',coloName:'LAX'}]}]},
    ingress:id==='local' ? {Err:{message:'This tunnel manages ingress locally. Check the cloudflared YAML on the origin.'}} :
      {Ok:[{hostname:'dashboard.harbor.example',path:null,service:'https://localhost:8000'}]},
  }
}
export const sampleApps: ListPage<AccessApp> = {totalPages:1,items:[
  {id:'demo-access',name:'Private dashboard',domain:'dashboard.harbor.example',type:'self_hosted',selfHostedDomains:null},
]}
export const samplePolicies: ListPage<AccessPolicy> = {totalPages:1,items:[
  {id:'demo-policy',name:'Team users',decision:'allow',precedence:1},
]}
