import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

export type PangolinSite = {siteId:number;name:string;online:boolean|null;type:string|null}
type PrivateResource = {siteResourceId:number;name:string;mode:string|null;enabled:boolean|null;siteNames:string[]|null}
type Target = {targetId:number;port:number|null;siteName:string|null;enabled:boolean|null;healthStatus:string|null;hcEnabled:boolean|null}
export type PangolinResource = {
  resourceId:number;name:string;fullDomain:string|null;mode:string|null;enabled:boolean|null;
  health:string|null;authentication:'protected'|'not_protected'|'transport_only'|'unknown';targets:Target[]|null
}
export type PangolinDomain = {domainId:string;baseDomain:string;verified:boolean;type:string|null}
export type TargetState = {siteId:number;ip:string;method:string|null;port:number;enabled:boolean}
export type PangolinBackend = TargetState & {targetId:number;resourceId:number;mode:string|null;siteName:string|null;hcEnabled:boolean|null;hcHealth:string|null}
export type PublicDetail = PangolinResource & {targetCount:number|null;targetError:{message:string}|null;safeToEnable:boolean;backends:PangolinBackend[]}
type Expected = Pick<PangolinResource,'name'|'fullDomain'|'mode'|'enabled'>
export type PublicChange = {operation:'create';domainId:string;expectedBase:string;subdomain:string|null;name:string}
  | {operation:'rename';resource:number;expected:Expected;name:string}
  | {operation:'setEnabled';resource:number;expected:Expected;enabled:boolean}
  | {operation:'remove';resource:number;expected:Expected;confirmName:string}
  | {operation:'addTarget';resource:number;expected:Expected;next:TargetState}
  | {operation:'editTarget';resource:number;expected:Expected;target:number;previous:TargetState;next:TargetState}
  | {operation:'removeTarget';resource:number;expected:Expected;target:number;previous:TargetState}

export const pangolinApi = {
  sites:(id:string,page:number) => invoke<ListPage<PangolinSite>>('pangolin_sites',{id,page}),
  resources:(id:string,page:number) => invoke<ListPage<PangolinResource>>('pangolin_resources',{id,page}),
  domains:(id:string) => invoke<PangolinDomain[]>('pangolin_domains',{id}),
  publicDetail:(id:string,resource:number,page:number) => invoke<PublicDetail>('pangolin_public_detail',{id,resource,page}),
  publicChange:(id:string,change:PublicChange) => invoke<PangolinResource|null>('pangolin_public_change',{id,change}),
  privateResources:(id:string,page:number) => invoke<ListPage<PrivateResource>>('pangolin_private_resources',{id,page}),
}

export const samplePrivateResources: ListPage<PrivateResource> = {totalPages:1,items:[
  {siteResourceId:1,name:'Lab storage',mode:'host',enabled:true,siteNames:['private-lan']},
]}
export const sampleSites: ListPage<PangolinSite> = {totalPages:1,items:[
  {siteId:1,name:'harbor-relay',online:true,type:'newt'},
  {siteId:2,name:'private-lan',online:null,type:'local'},
]}
export const sampleResources: ListPage<PangolinResource> = {totalPages:1,items:[
  {resourceId:1,name:'Home dashboard',fullDomain:'dashboard.pinhole.example',mode:'http',enabled:true,health:'healthy',authentication:'protected',
    targets:[{targetId:1,port:8443,siteName:'harbor-relay',enabled:true,healthStatus:'healthy',hcEnabled:true}]},
  {resourceId:2,name:'Local relay',fullDomain:null,mode:'tcp',enabled:true,health:null,authentication:'transport_only',
    targets:[{targetId:2,port:9443,siteName:'private-lan',enabled:true,healthStatus:null,hcEnabled:false}]},
]}
