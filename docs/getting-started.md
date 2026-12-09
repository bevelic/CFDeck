# Getting started

CFDeck brings common Cloudflare tools into one workspace. Choose the services you want to manage, such as Tunnel, DNS, R2, or Workers. Connect Cloudflare with your account ID and an API token with the relevant permissions.

CFDeck encrypts credentials on this device. On macOS the encryption key is stored next to the encrypted account file in CFDeck’s app data, with access restricted by file permissions. Keep the folder private: anyone who gets both files can read the saved tokens. Windows and Android still use Credential Manager and Keystore. You do not need a separate CFDeck account or passphrase. To build from source, see the [development guide](development.md).

When upgrading an existing macOS installation, choose **Move to local storage** once to keep your saved accounts. macOS may ask for your login Keychain password. If you cancel, your saved accounts are unchanged and you can retry. Later launches do not access Keychain.

On first launch CFDeck uses Simplified Chinese. To switch to English, open **设置 → 界面语言** and select **English**. On macOS, press **⌘,** or choose **Settings** from the CFDeck application menu. On macOS and Windows, open **Settings → Desktop shortcuts** to enable the system-wide command palette shortcut (⌘K or Ctrl+K). The palette works inside the CFDeck window even when the system shortcut is off. The tray menu opens Overview, the palette, or Settings.

Upgrading from v1.0.0? Choose **Import previous accounts** before connecting, and enter the old CFDeck passphrase once. Import keeps the old encrypted file intact. If you would rather reconnect the services, use **Connect Cloudflare** or **More connection options**.

On Android 17 and later, use **Settings → Android local network** if a private Headscale or Pangolin server, or your proxy, is on the local network. Public provider endpoints do not require this permission. You can revoke it in Android's system settings.

## Choose an installer

Use the [project Releases page](https://github.com/bevelic/CFDeck/releases). Choose the current release and compare the installer with its SHA256SUMS file.

| Device | Expected file | Installation and first check |
|---|---|---|
| Mac with Apple Silicon (arm64) | Apple Silicon DMG | Compare the checksum, open the disk image, and move CFDeck to Applications. macOS may warn because the app is not notarized. |
| Windows 11 x64 | MSI, or the EXE installer | Compare the checksum, then run one installer and launch CFDeck from Start. Windows may warn because the installer is unsigned. |
| Android arm64-v8a (Android 7.0 / API 24 or newer) | Signed arm64-v8a APK | Verify the release and signer, allow installation from the selected source if required, install, then remove that source permission if desired. Keep the same signer for updates. |

Compare hashes locally with `shasum -a 256 FILE` on macOS or `Get-FileHash FILE -Algorithm SHA256` in PowerShell. A checksum detects file corruption; it does not replace checking publisher identity. If a signature, hash or platform does not match, stop rather than bypassing OS protections.

## Connect Cloudflare

1. Find your Cloudflare account ID and create an API token with the [permissions](token-permissions.md) for the Cloudflare products you use. Save the ID and token to open **Overview**. The app saves your credentials locally and does not require DNS or Tunnel permissions just to connect.
2. Under **Settings → Cloudflare**, edit the default token to name it or limit the features that can use it. Leave the token field blank to keep the current secret. To use a separate token for features such as Tunnel and Access, select **Add dedicated token** and assign those features. The dedicated token takes priority, and CFDeck does not switch tokens after a permission error. **Delete token** removes it from this device; use Cloudflare to revoke it.
3. For a different Cloudflare account, create another profile under **Settings → Accounts**. Add R2 object credentials under **Cloudflare → R2 object access (S3)**. Connect Tailscale, Headscale, Pangolin or Resend under **Optional integrations**, using credentials issued by the service or instance.
4. **Verify connections → Run checks** can confirm that a Cloudflare token is active. Open a feature to check that it can access the intended resources. Changes require both the appropriate Cloudflare permission and **Allow changes after confirmation** on the credential used by that feature.

Already connected? CFDeck keeps your existing token and configuration. Unless you limit the default token, features without a dedicated token can keep using it. Older CFDeck versions may ignore assignments or discard token settings they do not recognize when saving the profile.

## Use the Cloudflare tools

### Overview

Each card loads on its own for the selected profile. A dash means the provider did not return a usable value. Gateway cards use today's Cloudflare analytics for the first gateway returned, or a labeled summary of its newest Legacy Logs page. Open **Edge & AI** to choose another gateway. R2 shows the most recent payload-byte snapshot in the past seven days for the configured default bucket. It is not a billing total. The R2 and Cloudflare credentials must point to the same account to display that snapshot.

### R2 storage

Under **Settings → Cloudflare → R2 object access (S3)**, add the Access Key ID and Secret Access Key for the same Cloudflare account and choose the bucket. Enter an optional HTTPS origin to generate copyable public links. CFDeck does not verify that a manually configured origin is bound to that bucket. Uploading a file does not make a private bucket public. Choose **Object details → Download object** to save a private object up to 256 MiB using the system file picker. On desktop, **Upload clipboard image** in the command palette reads a copied image on demand. On macOS, the CFDeck menu bar icon accepts one regular file up to 16 MiB at a time and opens the upload review. You can also drop a file into R2 Tools. Review the bucket and object name before uploading. Files over 8 MiB use multipart upload; keep the Tools page open to pause and resume it. If the final response is lost, use **Check upload result** before retrying.

The **R2 buckets** section uses the connected Cloudflare API token. In the default jurisdiction, you can filter the list, create a bucket, set the default storage class for new objects or delete an empty bucket. CFDeck checks for objects before attempting to delete a bucket. The bucket list does not require S3 credentials, but opening its objects does.

Use **Bucket CORS** to view or replace the policy JSON for a bucket, or to remove its rules. Check the origins before saving: a policy change does not grant access to private objects. If cached responses for a custom domain still carry old headers, check the [Cloudflare CORS guide](https://developers.cloudflare.com/r2/buckets/cors/).

In the object browser, select up to 25 objects on the current page and review the names before deleting. CFDeck checks each object before deletion and verifies each result separately. Stop other clients from writing the selected names during deletion; Cloudflare’s S3 reference does not document an atomic ETag condition for R2 deletes.

Select **Copy object** to create a second object of up to 256 MiB in the same bucket. Enter the new full object key. The copy keeps the contents and the media type of supported images. Other media types use `application/octet-stream`. The copy omits other metadata and cannot overwrite an existing key.

### DNS, certificates, and redirects

**Domains → DNS records** defaults to **All zones**. Enter part of a name and press Enter. For example, `blo` finds `blog.example.com` even if its zone is on a later page of the picker. Results are grouped by zone. If a zone cannot be searched, CFDeck reports incomplete coverage. To edit a result, give the token **DNS Write** and allow changes in CFDeck. Review the record name and target before saving. To browse or add records, choose a specific zone.

When adding a record in `example.com`, enter `@` for `example.com`, `test` for `test.example.com`, or a full name in that zone, such as `api.test.example.com`.

To search across connected accounts, open the command palette with Cmd/Ctrl+K, enter a domain, record or tunnel name, then choose **Search connected accounts**. For queries containing a dot and with tunnels included, CFDeck searches up to eight remote ingress configurations per profile. Local YAML cannot be searched. CFDeck sends the query to Cloudflare only after you submit it. Results identify the profile and indicate partial coverage; choosing a result opens the matching profile and resource. The palette also takes you directly to the Email Routing alias form. For Bulk Redirects, creating a list does not route traffic. CFDeck reports item edits as complete only after Cloudflare confirms them. To activate a list, attach an account rule from the list view and confirm its scope. You can pause, re-enable or detach rules created by CFDeck. Change other rules in the Cloudflare dashboard.

For lists with up to 500 entries, CFDeck can edit a redirect after showing the before and after values. Cloudflare saves by replacing the entire list. CFDeck checks for other changes immediately before saving and verifies the result after the operation completes. Avoid simultaneous edits in another dashboard.

Open **Import DNS zone** to preview up to 100 records from a UTF-8 BIND file of up to 256 KiB. Remove SOA and apex nameserver records before previewing. The import only adds records at unused names. It skips file comments and tags and creates DNS-only records, which can expose origin addresses. Use **DNS export and batch actions** to download the zone or review a proxy change or deletion for selected records.

Open **SSL certificates** to check the selected zone’s encryption mode and certificate status. With zone write permissions, switch between Automatic and Custom SSL/TLS, change the encryption level in Custom mode, or toggle Universal SSL. Verify the origin certificate for Full (strict) and check edge certificate coverage before disabling Universal SSL.

### Email Routing and Resend

Use **Tools → Email Routing** to select a zone and a verified forwarding address. Use a generated or named alias and review it before saving. You can change or disable an ordinary forwarding rule, delete it, and request a verification email for a new destination. Catch-all can drop or forward unmatched mail; Worker-managed rules stay visible and must be changed in Cloudflare. CFDeck does not enable Email Routing or change MX records.

Use **Tools → Resend** to review and send a plain text test or alert from a verified sending domain. Leave the schedule empty to send now, or select a local time in the next 30 days. Resend acceptance does not confirm delivery. After a network error, retry the same request while its confirmation remains open, or check the Resend dashboard before starting a fresh send. An optional observation credential lets you read usage, logs and message status. With a schedule management credential, open a scheduled message to review a new time or confirm cancellation.

### Network and access

In **Network**, connect Tailscale or Headscale to view device status, IP addresses and available registration details. The list reports connection to the control plane. Open device details to review a rename or remove a device after typing its full name. Removing a device can interrupt active connections and any routes it provides, and the device must register again to reconnect. Open route details to review advertised and approved default and subnet routes. Use the native VPN client to choose your own device's exit node.

For Cloudflare Zero Trust, open **Network → Cloudflare Tunnel**. Add, rename or inspect a tunnel. Remote tunnels can edit public ingress mappings; local tunnels use the cloudflared YAML file. Private hostname and CIDR routes are separate. To delete a tunnel, stop cloudflared on the hosts, migrate or explicitly remove private routes, and open **Review tunnel deletion**. Check possible DNS/Access dependencies before confirming. Existing DNS and Access configuration stays in place. For Pangolin, enter the Integration API HTTPS origin without `/v1` and use an organization key. CFDeck reports sites, public and private resources, target health, and configured authentication separately when the instance supports the relevant APIs. With confirmed writes enabled, create a public HTTP resource, rename or pause it, and add, edit, or remove its HTTP/HTTPS/h2c backends. Remove all targets before deleting a resource. CFDeck requires a verified domain for creation and reported HTTPS and SSO before enabling a public resource. Manage private resources, site provisioning, and authentication policies in Pangolin.

Under **Access applications**, expand a self-hosted application to manage its own policies. Use an unused precedence number and review the effect before confirming. To edit a policy shared by several applications, open **Reusable Access policies**.

### Workers, Pages, and AI

In **Edge & AI**, review Worker versions, binding names and types, custom domains and zone routes. For a version in the 10 most recent deployments, review the live traffic split before rolling back. Rollback sends all requests to the selected version across the Worker's routes and domains. It does not restore data or bypass Cloudflare's deployment checks, and can take time to reach the entire network. For Pages, manage custom domains, retry a failed build or review a production rollback to a successful deployment. Cloudflare can accept a retry before the deployment starts.

AI Gateway shows requests, cache hits and tokens from sampled Cloudflare GraphQL analytics. Choose today (UTC), the last seven days or the last 30 days. Data availability depends on the account. The Legacy Logs panel reports separate samples for the current page and does not open individual prompt or response bodies. Newer Gateway accounts may use [Workers Logs](https://developers.cloudflare.com/ai-gateway/observability/logging/); check the Cloudflare dashboard when the legacy panel has no data. Expand Route history to see Cloudflare’s versions and deployments. Gateway settings show the default cache TTL, invalidation, rate limit and retry policy when Cloudflare reports them. A configured fallback does not establish whether a provider is currently reachable.

Search the **Workers AI** model catalog without running inference. The console can send one text input to BGE or one WAV file up to 2 MiB to Whisper. Review the input and confirm before it goes to Cloudflare. The 10,000 free Neurons reset at 00:00 UTC. CFDeck estimates the remaining amount from today's Workers AI analytics when the account exposes them. Analytics can lag; confirm billing in the Cloudflare dashboard. If analytics are unavailable, you can record today's dashboard value on this device. CFDeck labels the manual value and clears it from view at the next UTC day.

## Android shortcuts

On Android, use the system **Share** menu and choose **CFDeck**. Pick a shared file under **Tools**, then review the destination before uploading. The app accepts up to four files of 16 MiB each and discards pending copies after 15 minutes. Use the Network tab to reach both private network devices and DNS. Swipe left on a Tailnet device to copy its first IP, or on an R2 object to copy its configured public link. Swipe right on an editable DNS record to toggle Cloudflare proxy; the visible buttons perform the same actions.

## When a panel has no data

“No resources,” “permission denied,” “last observed,” and “unavailable” are distinct states. Check the profile, service URL, scope and date range before changing credentials. A disabled Pangolin API or unsupported metrics dataset should leave other providers usable. An account ID and email cannot authenticate a Cloudflare API Token request. Delete or rotate a compromised key at its provider; removing a local profile alone cannot revoke it.
