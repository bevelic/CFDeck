import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

type Outcome<T> = {Ok:T}|{Err:{message:string}}
export type Tunnel = {id:string;name:string;status:string|null;configSrc:string|null}
type EdgeLink = {id:string|null;coloName:string|null;isPendingReconnect:boolean|null}
type Connector = {id:string|null;version:string|null;runAt:string|null;connections:EdgeLink[]|null}
type Mapping = {hostname:string;path:string|null;service:string|null}
export type TunnelDetail = {connectors:Outcome<Connector[]>;ingress:Outcome<Mapping[]>}
export type AccessApp = {id:string;name:string|null;domain:string|null;type:string|null;selfHostedDomains:string[]|null}
export type AccessPolicy = {id:string|null;name:string|null;decision:string|null;precedence:number|null}

export const trustApi = {
  tunnels: (id:string,page:number) => invoke<ListPage<Tunnel>>('cf_tunnels',{id,page}),
  tunnel: (id:string,tunnel:string) => invoke<TunnelDetail>('cf_tunnel_detail',{id,tunnel}),
  apps: (id:string,page:number) => invoke<ListPage<AccessApp>>('cf_access_apps',{id,page}),
  policies: (id:string,app:string,page:number) => invoke<ListPage<AccessPolicy>>('cf_access_policies',{id,app,page}),
}

export const sampleTunnels: ListPage<Tunnel> = {totalPages:1,items:[
  {id:'shared',name:'harbor-origin',status:'degraded',configSrc:'cloudflare'},
  {id:'local',name:'homelab',status:'healthy',configSrc:'local'},
]}
export function sampleTunnel(id:string): TunnelDetail {
  return {
    connectors:{Ok:[{id:'example-connector',version:'2026.10.1',runAt:null,
      connections:[{id:'c1',coloName:'SJC',isPendingReconnect:false},{id:'c2',coloName:'LAX',isPendingReconnect:true}]}]},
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
