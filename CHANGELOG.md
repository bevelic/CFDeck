# Changelog

## [1.2.2] - 2026-12-10

- Stop repeated macOS Keychain prompts by using a private local file for the encryption key. Existing accounts can move their key once without re-entering tokens.

## [1.2.1] - 2026-12-10

- Create and edit DNS records with short names such as `test`. CFDeck shows the full name and appends the selected zone when saving.
- Rename, replace, limit or delete the default Cloudflare API token in Settings. Dedicated tokens take priority for their assigned features.
- Find Tailscale, Headscale, Pangolin and Resend under Optional integrations.

## [1.2.0] - 2026-12-08

- Set up Cloudflare once per profile. Use one default API token across products or assign named tokens to one or more features. Existing tokens stay connected as defaults.
- Add R2 S3 keys under the same Cloudflare account for object access. Find Resend once under Other providers and choose the purpose of its key.
- New connections open Overview without requiring DNS or Tunnel permissions. Check token status separately from product permissions.

## [1.1.1] - 2026-12-08

- DNS opens in All zones. Search by part of a record name across the selected Cloudflare account, then edit matching records in their own zones.

## [1.1.0] - 2026-12-08

- Search tunnel names and public hostnames from the command palette and open results in the matching account.

- Manage Cloudflare Tunnels in Network: create and rename a tunnel, edit remote hostname mappings, add, edit, move or remove private routes, and permanently delete an inactive tunnel after reviewing its dependencies.
- List, create and edit Cloudflare virtual networks, change the account default, or delete an unused non-default network.
- Review individual cloudflared connectors, disconnect a selected connector, and retrieve or rotate the deployment token of a Cloudflare-managed tunnel.
- Find, publish or remove a proxied CNAME for a tunnel hostname in a DNS zone owned by the same account.
- Inspect Access destinations and create, edit or remove reusable account policies. A reusable policy can only be deleted if Cloudflare confirms it has no applications.
- Create, edit and remove self-hosted Access apps, configure public hostnames, and link or reorder reusable policies.
- Create, edit, reorder or delete a policy that belongs to one self-hosted Access app.
- Export the Cloudflare BIND zone file, or review and apply proxy changes or deletions for up to 25 explicitly selected DNS records.
- Preview a BIND file, check for conflicts and import records into unused DNS names.
- View and change a zone’s automatic or custom SSL/TLS setting, its encryption level and Universal SSL.
- Filter DNS records on the server. Edit CAA, SRV, HTTPS and SVCB records, comments and tags. Review Edge certificate expiration and Registrar details. Edit Bulk Redirect entries after a full-list preview, update list descriptions, and detach CFDeck-managed rules.
- Download R2 objects privately with S3 credentials, inspect object metadata, and detach custom domains. Manage regular email forwarding rules and request verification for a new destination. Check the status of an individual Resend message.
- Find and create R2 buckets in the default jurisdiction. Change the storage class for new objects or remove an empty bucket after review.
- View, replace or remove an R2 bucket’s CORS policy after reviewing the full JSON.
- Review and delete up to 25 selected R2 objects at a time with a separate result for each object.
- Copy an object of up to 256 MiB in the same bucket without overwriting an existing key.
- Schedule Resend emails, review a new send time or cancel a pending message with a schedule management credential.
- Inspect, rename and remove Tailscale and Headscale devices. Approve or revoke individual advertised subnet routes. View Access app and policy details and Pangolin private resources.
- Create, rename, pause or remove a Pangolin public HTTP resource. Manage its backend targets and retain existing health check settings during edits.
- Manage Pages custom domains and roll back production to a selected successful deployment. Inspect Worker version bindings and zone routes, and review a rollback before sending all traffic to a recently deployed version. Browse the Workers AI catalog and select a date range for AI Gateway analytics. See cache, rate limit and retry settings, fallback destinations, and route version and deployment history.

## [1.0.1]

- Connect Cloudflare from the first screen, then open your domain list. Settings can allow DNS changes without asking for the token again.
- Save tokens with a key protected by the operating system. CFDeck opens saved accounts without an app passphrase. Import v1.0.0 accounts once with the old passphrase.
- Keep sample data under Settings before connecting, and remove mode labels from the account workspace and desktop menu.
- Update the website and setup guides around account connection and DNS management.

## [1.0.0]

- Add a local Demo and encrypted Live workspaces with per-profile credentials and network proxy settings.
- Manage Cloudflare DNS and Bulk Redirects. Review SSL and Registrar data, tunnel connections, and Access policies.
- Upload R2 objects, review custom domain exposure, and manage Email Routing aliases or send test mail with Resend.
- Monitor Tailscale, Headscale and Pangolin networks, and inspect Workers and Pages deployments.
- View AI Gateway analytics, estimate Workers AI allowance, and try embeddings or transcription after confirming the input.
- Start in Simplified Chinese and switch to English in Settings. Use the desktop command palette, macOS Settings shortcut, or Android share sheet and swipe actions.
