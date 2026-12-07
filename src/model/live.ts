import { invoke } from '@tauri-apps/api/core'

export const providers = ['cloudflare', 'tailscale', 'headscale', 'pangolin', 'resend', 'resend_observe', 'resend_schedule', 'r2'] as const
export type Provider = typeof providers[number]
export const providerLabels: Record<Provider, string> = {
  cloudflare: 'Cloudflare', tailscale: 'Tailscale', headscale: 'Headscale',
  pangolin: 'Pangolin', resend: 'Resend (sending)', resend_observe: 'Resend (usage and logs)', r2: 'R2 S3',
  resend_schedule: 'Resend (schedule management)',
}
export type Credential = { secret: string; resource: string; origin?: string; keyId?: string; bucket?: string; allowWrites: boolean }
export type CredentialSummary = Omit<Credential, 'secret' | 'keyId'> & { provider: Provider }
export type Proxy = { mode: 'system' | 'direct' } | { mode: 'custom'; url: string; username?: string; password?: string }
export type Profile = { id: string; name: string; proxyMode: Proxy['mode']; credentials: CredentialSummary[] }
type VaultStatus = { exists: boolean; unlocked: boolean; legacy: boolean }
export type Probe = { provider: Provider; available: boolean; detail?: { kind: string; message: string; status?: number } }

export function errorText(error: unknown) {
  return typeof error === 'object' && error !== null && 'message' in error && typeof error.message === 'string'
    ? error.message
    : 'CFDeck could not complete the operation.'
}

export const live = {
  status: () => invoke<VaultStatus>('vault_status'),
  initialize: () => invoke<Profile[]>('vault_initialize'),
  migrate: (password: string) => invoke<Profile[]>('vault_migrate', { password }),
  profiles: () => invoke<Profile[]>('profile_list'),
  create: (name: string) => invoke<Profile>('profile_create', { name }),
  remove: (id: string) => invoke<void>('profile_remove', { id }),
  credential: (id: string, provider: Provider, credential: Credential | null) =>
    invoke<Profile>('profile_credential', { id, provider, credential }),
  proxy: (id: string, config: Proxy) => invoke<Profile>('profile_proxy', { id, config }),
  probe: (id: string) => invoke<Probe[]>('profile_probe', { id }),
  connectCloudflare: (input: { id?: string; accountId: string; token: string; allowWrites: boolean; tunnelOnly?: boolean }) =>
    invoke<Profile>('cf_connect', input),
  setCloudflareWrites: (id: string, enabled: boolean) => invoke<Profile>('cf_set_writes', { id, enabled }),
}
