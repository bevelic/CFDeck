import { invoke } from '@tauri-apps/api/core'

export type TailnetProvider = 'tailscale' | 'headscale'
export type Device = {id: string;name: string;addresses: string[];online: boolean|null;lastSeen: string|null}
export type DeviceDetail = Device & {registeredOn:string|null;keyExpiresOn:string|null;keyExpiryDisabled:boolean|null;os:string|null;clientVersion:string|null;tags:string[]|null}
type DeviceTarget = Pick<DeviceDetail,'name'|'addresses'|'registeredOn'>
export type DeviceChange = {operation:'rename';expected:DeviceTarget;name:string} | {operation:'remove';expected:DeviceTarget;confirmName:string}
export type Routes = {advertised: string[]|null;approved: string[]|null}

export const exitRoutes = ['0.0.0.0/0','::/0']

export function exitState(routes: Routes) {
  const advertised = routes.advertised?.filter(route => exitRoutes.includes(route)) ?? []
  const approved = routes.approved?.filter(route => exitRoutes.includes(route)) ?? []
  return {advertised,approved,known:routes.approved != null && routes.advertised != null}
}

export const tailnetApi = {
  devices: (id: string, provider: TailnetProvider) => invoke<Device[]>('tailnet_devices',{id,provider}),
  device: (id:string,provider:TailnetProvider,device:string) => invoke<DeviceDetail>('tailnet_device',{id,provider,device}),
  changeDevice: (id:string,provider:TailnetProvider,device:string,change:DeviceChange) =>
    invoke<DeviceDetail|null>('tailnet_device_change',{id,provider,device,change}),
  routes: (id: string, provider: TailnetProvider, device: string) => invoke<Routes>('tailnet_routes',{id,provider,device}),
  change: (id: string, provider: TailnetProvider, device: string, expected: string[], enabled: boolean, subnet?: string) =>
    invoke<Routes>('tailnet_exit',{id,provider,change:{device,expected,enabled,subnet}}),
}

export const sampleDevices: Record<TailnetProvider, Device[]> = {
  tailscale:[
    {id:'sample-local',name:'workstation',addresses:['192.0.2.17'],online:true,lastSeen:null},
    {id:'sample-exit',name:'relay',addresses:['192.0.2.18','2001:db8::18'],online:true,lastSeen:null},
  ],
  headscale:[{id:'sample-node',name:'home-lab',addresses:['192.0.2.19'],online:null,lastSeen:null}],
}

export function sampleRoutes(device: string, approved: boolean): Routes {
  return device === 'sample-exit'
    ? {advertised:exitRoutes,approved:approved ? [...exitRoutes,'198.51.100.0/24'] : ['198.51.100.0/24']}
    : {advertised:[],approved:[]}
}
