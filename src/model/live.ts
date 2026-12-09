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
export const cloudflareProducts = {
  domains: 'DNS and SSL/TLS', registrar: 'Registrar', redirects: 'Bulk Redirects', tunnel: 'Cloudflare Tunnel',
  access: 'Cloudflare Access', r2: 'R2 bucket management', email_routing: 'Email Routing',
  workers: 'Workers', pages: 'Pages', ai_gateway: 'AI Gateway', workers_ai: 'Workers AI',
} as const
export type CloudflareProduct = keyof typeof cloudflareProducts
type DefaultTokenPolicy = { label: string | null; products: CloudflareProduct[] | null }
export type ScopedToken = { id: string; label: string; products: CloudflareProduct[]; resource: string; allowWrites: boolean }
type ScopedTokenChange = {operation: 'remove'; tokenId: string} |
  {operation: 'save'; tokenId?: string; label: string; accountId: string; secret: string; products: CloudflareProduct[]; allowWrites: boolean} |
  {operation: 'saveDefault'; accountId: string; secret: string; policy: DefaultTokenPolicy; allowWrites: boolean}

export type Proxy = { mode: 'system' | 'direct' } | { mode: 'custom'; url: string; username?: string; password?: string }
export type Profile = { id: string; name: string; proxyMode: Proxy['mode']; credentials: CredentialSummary[]; cloudflareTokens?: ScopedToken[]; cloudflareDefault?: DefaultTokenPolicy | null }
type VaultStatus = { exists: boolean; unlocked: boolean; legacy: boolean; needsKeychainMigration: boolean }
export type Probe = { provider: Provider; tokenId?: string | null; available: boolean; detail?: { kind: string; message: string; status?: number } }

export function cloudflareCredential(profile: Profile | undefined, product: CloudflareProduct) {
  const dedicated = profile?.cloudflareTokens?.find(token => token.products.includes(product))
  const allowed = profile?.cloudflareDefault?.products
  return dedicated ?? (!allowed || allowed.includes(product) ? profile?.credentials.find(item => item.provider === 'cloudflare') : undefined)
}

export function hasCredentials(profile: Profile) {
  return profile.credentials.length > 0 || Boolean(profile.cloudflareTokens?.length)
}

export function errorText(error: unknown) {
  return typeof error === 'object' && error !== null && 'message' in error && typeof error.message === 'string'
    ? error.message
    : 'CFDeck could not complete the operation.'
}

export const live = {
  status: () => invoke<VaultStatus>('vault_status'),
  initialize: () => invoke<Profile[]>('vault_initialize'),
  migrate: (password: string) => invoke<Profile[]>('vault_migrate', { password }),
  migrateKeychain: () => invoke<Profile[]>('vault_migrate_keychain'),
  profiles: () => invoke<Profile[]>('profile_list'),
  create: (name: string) => invoke<Profile>('profile_create', { name }),
  remove: (id: string) => invoke<void>('profile_remove', { id }),
  credential: (id: string, provider: Provider, credential: Credential | null) =>
    invoke<Profile>('profile_credential', { id, provider, credential }),
  proxy: (id: string, config: Proxy) => invoke<Profile>('profile_proxy', { id, config }),
  probe: (id: string) => invoke<Probe[]>('profile_probe', { id }),
  connectCloudflare: (input: { id?: string; accountId: string; token: string; allowWrites: boolean }) =>
    invoke<Profile>('cf_connect', input),
  scopedToken: (id: string, change: ScopedTokenChange) => invoke<Profile>('cf_scoped_token', { id, change }),
}
