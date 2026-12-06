# Credentials and permissions

CFDeck is not released yet. This guide describes the credentials planned for Live profiles. **Demo requires none.** Enable one connector at a time, restrict it to the selected accounts, zones, buckets or sending domains, and verify a read operation before granting write access. Do not put keys into issues, screenshots, frontend environment variables or Git.

## Cloudflare

Use the [API token creation guide](https://developers.cloudflare.com/fundamentals/api/get-started/create-token/). Choose the correct resource scope (zone or account), then restrict the included resources. Start with a **user API token** for your own account. [Account-owned tokens](https://developers.cloudflare.com/fundamentals/api/get-started/account-owned-tokens/) do not support every product, including Registrar. An email and account ID identify resources; neither authenticates a request. CFDeck does not need your Global API Key.

The names below are API permission groups; the dashboard can display them as resource + Read/Edit. The [permissions reference](https://developers.cloudflare.com/fundamentals/api/reference/permissions/) and each operation's [API reference](https://developers.cloudflare.com/api/) are authoritative. Keep optional mutation credentials separate where possible.

| Feature | Start with | Only for the indicated action |
|---|---|---|
| Zones / DNS | Zone Zone Read + DNS Read, restricted to selected zones | DNS Write for record edits, deletion and proxy changes. |
| Universal SSL / certificate packs | SSL and Certificates Read on the zone | No certificate issuance required. [Origin CA list](https://developers.cloudflare.com/api/resources/origin_ca_certificates/methods/list/) documents token support but does not specify a minimum group; treat unavailable as unknown. |
| Domain expirations | User token scoped to the relevant account; verify [List Registrations](https://developers.cloudflare.com/api/resources/registrar/subresources/registrations/methods/list/) separately | No purchase or transfer rights required by the design. The operation does not publish an accepted-permission list; do not grant broad write access just to populate a card. |
| Bulk Redirects | Account Filter Lists Read; Mass URL Redirects Read to inspect rule activation | Account Filter Lists Edit to change list items; Mass URL Redirects Write to activate a redirect rule. |
| Tunnel / Access | Cloudflare Tunnel Read; Access: Apps Read and Access: Policies Read (or the combined Apps and Policies Read group) | No tunnel secret, connector token or Access write grant for observation. |
| Email Routing | Email Routing Rules Read, Zone Settings Read for routing settings, Email Routing Addresses Read on the account to select verified destinations | Email Routing Rules Write for generated aliases or catch-all edits. No DNS change is needed merely to view existing routing. |
| Workers / Pages | Workers Metadata Read-Only where accepted for scripts/deployments/domains; Workers Routes Read for zone routes; Pages Read for project/deployment/domain inspection | Pages Write only to retry a selected deployment. No Workers editing capability needed. |
| AI Gateway / R2 metrics | Account Analytics Read for supported account GraphQL datasets; AI Gateway Metadata Read where accepted for gateway metadata/legacy log list | Workers Logs is a separate access path; do not assume the legacy permission authorizes every log backend. See [Gateway logging](https://developers.cloudflare.com/ai-gateway/observability/logging/). |
| Workers AI | The [inference operation](https://developers.cloudflare.com/api/resources/ai/methods/run/) lists Workers AI Read among accepted groups | A token accepted for inference can incur usage even with “Read” in its name. Grant separately; free allowance is not a spending cap on paid plans. |
| R2 objects | Use [R2 S3 credentials](https://developers.cloudflare.com/r2/api/tokens/) with Object Read only on the chosen bucket | Use Object Read & Write for upload/delete. Custom-domain attachment uses the Cloudflare control plane, not the S3 secret. Existing public domains can be entered explicitly; do not grant admin rights to upload an image. |

Store the R2 access key ID and secret together with the correct account endpoint/jurisdiction. A public serving domain is separate from the authenticated S3 endpoint. Do not publish a bucket just to test credentials.

## Other providers

- **Tailscale:** Choose scoped [trust credentials](https://tailscale.com/docs/reference/trust-credentials). Use devices:core:read for inventory and devices:routes:read for route details; add devices:routes only to approve advertised routes. Tailnet API access does not select an exit node on someone else's device. Use the [native client](https://tailscale.com/docs/features/exit-nodes) for that choice.
- **Headscale:** Supply the HTTPS URL of your own instance and an API key issued by its administrator. Consult the [versioned API guidance](https://headscale.net/stable/ref/api/) and the instance's Swagger. A Headscale key does not inherit the granular scopes of Tailscale credentials. Check compatibility before enabling mutations.
- **Pangolin:** Enable the [Integration API](https://docs.pangolin.net/self-host/advanced/integration-api) on your instance, configure its API URL and organization, then create an organization-scoped key for reading sites and public resources. Confirm the API version and available operations against that instance's documentation. No root-level key is needed for the planned organization view. If a protection switch is unavailable, change it in the instance UI.
- **Resend:** Create a [sending_access key](https://resend.com/docs/api-reference/api-keys/create-api-key) restricted to a verified domain to send a test email. For optional sent summaries, [usage](https://resend.com/docs/api-reference/usage/retrieve-usage) and [request logs](https://resend.com/docs/api-reference/logs/list-logs), configure a separate **Resend (usage and logs)** credential. Resend does not offer a dedicated read-only key for these views, so this requires a full-access key. CFDeck uses that key only for reads and excludes recipient addresses, subjects and message bodies from the sent summaries.

To rotate a credential, issue a replacement at the provider, update the local profile, test the narrowest read/action, then revoke the old credential at its issuer. If a key leaks, revoke it immediately and review provider activity; deleting a screenshot or local profile does not revoke a token.
