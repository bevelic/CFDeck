# Getting started

The Demo is built into CFDeck and needs no credentials. If a signed installer isn't on the project Releases page yet, use the [development guide](development.md) to build from source. If you tried a pre-release Stronghold build, CFDeck keeps that local vault file intact. Create a new encrypted vault and re-enter the provider credentials.

On first launch CFDeck uses Simplified Chinese. To switch to English, open **设置 → 界面语言** and select **English**. You can switch in Demo or Live, and the choice is saved on this device. On macOS, press **⌘,** or choose **Settings** from the CFDeck application menu. On macOS and Windows, open **Settings → Desktop shortcuts** to enable the system-wide command palette shortcut (⌘K or Ctrl+K). The palette works inside the CFDeck window even when the system shortcut is off. The tray menu opens Overview, the palette, or Settings.

On Android 17 and later, use **Settings → Android local network** if a private Headscale or Pangolin server, or your proxy, is on the local network. Public provider endpoints do not require this permission. You can revoke it in Android's system settings.

## Choose an installer when v1.0.0 is published

Use the [project Releases page](https://github.com/bevelic/CFDeck/releases). Select the release tagged v1.0.0, check its supported OS versions and compare the file hash with SHA256SUMS. A source archive is not an installer.

| Device | Expected file | Installation and first check |
|---|---|---|
| Mac with Apple Silicon (arm64) | Apple Silicon DMG | Open the disk image, move CFDeck to Applications, launch it and verify the macOS publisher prompt. |
| Windows 11 x64 | MSI, or the EXE installer | Check publisher details, run one installer, then launch CFDeck from Start. Release notes will specify the WebView2 requirement. |
| Android arm64-v8a (Android 7.0 / API 24 or newer) | Signed arm64-v8a APK | Verify the release and signer, allow installation from the selected source if required, install, then remove that source permission if desired. Keep the same signer for updates. |

Compare hashes locally with `shasum -a 256 FILE` on macOS or `Get-FileHash FILE -Algorithm SHA256` in PowerShell. A checksum detects file corruption; it does not replace checking publisher identity. If a signature, hash or platform does not match, stop rather than bypassing OS protections.

## First five minutes

1. Select **Demo**. Open a domain from Overview and filter to A records. Toggle the proxy for a fictional record, return to the overview, then reset the demo profile.
2. Open Network. Compare a node's control connection with its route approval, and copy its example IP. On desktop use the command palette; on Android use the Network tab or the row's accessible action menu.
3. In Tools, open the sample R2 folder, try a simulated upload, or disable the example custom domain and check that its copy-link buttons disappear. Sample links are illustrative. Demo actions never call a provider.
4. To use live DNS, unlock or create the local vault, then add a Cloudflare credential with the account ID and read scopes from the [permissions guide](token-permissions.md). Check the account, resource scope, source and observation time before enabling writes.
5. For R2, add a separate S3 credential and choose the bucket. Enter an optional HTTPS origin to generate copyable public links. CFDeck does not verify that a manually configured origin is bound to that bucket. A private bucket does not become public by uploading a file. On desktop, the palette’s **Upload clipboard image** action reads a copied image on demand. On macOS, the CFDeck menu bar icon accepts one regular file up to 16 MiB at a time, and opens the upload review in the app. You can also drop a file directly into R2 Tools. In Live, review the bucket and object name before starting the upload. Files over 8 MiB use multipart upload. Keep the Tools page open to pause and resume it. If the final response is lost, use **Check upload result** to reconcile before retrying.

In **Live → Overview**, each card loads independently for the selected profile. A dash means the provider did not return a usable value. The Gateway cards prefer today's Cloudflare analytics for the first returned gateway. When needed, they show a labeled sample from its latest Legacy Logs page. Open Edge & AI to choose another gateway. R2 shows the most recent payload-byte snapshot in the past seven days for the configured default bucket. It is not a billing total. The R2 and Cloudflare credentials must point to the same account to display that snapshot.

In Live mode, the Domains view uses the selected profile and pages through zones and records. The filters search the loaded page. To search across connected accounts, open the command palette with Cmd/Ctrl+K, enter a domain or record query, then choose **Search connected accounts**. CFDeck sends the query to Cloudflare only after you submit it. Results identify the profile and indicate partial coverage; choosing a result opens the corresponding profile and record. The palette also takes you directly to the Email Routing alias form. Enable writes for that credential to add or edit A, AAAA, CNAME, TXT, and MX records. Review the record name and target before applying a change. For Bulk Redirects, creating a list does not route traffic. CFDeck reports item edits as complete only after Cloudflare confirms them. To activate a list, attach an account rule from the list view and confirm its scope. You can pause or re-enable rules created by CFDeck. Change other rules in the Cloudflare dashboard.

Use **Tools → Email Routing** to select a zone and a verified forwarding address. Review the generated alias before saving. Catch-all can drop or forward unmatched mail; Worker-managed rules stay visible and must be changed in Cloudflare. CFDeck does not enable Email Routing or change MX records.

Use **Tools → Resend** to review and send a plain text test or alert from a verified sending domain. Resend acceptance does not mean delivery. If delivery is unclear after a network error, retry the same request while the confirmation remains open, or check the Resend dashboard before starting a fresh send. To read quota and request logs, optionally configure a separate observation credential.

In **Network**, connect Tailscale or Headscale to view device status and IP addresses. The list reports connection to the control plane. Open **Exit routes** to review advertised and approved defaults. Approval is separate from selecting an exit node in the native VPN client. CFDeck never changes the local VPN connection.

For Cloudflare Zero Trust, review connector status and remote public hostname mappings in **Network**. Locally managed tunnels keep their mapping in the cloudflared YAML file. For Pangolin, enter the Integration API HTTPS origin without `/v1` and use an organization key. CFDeck reports sites, target health and configured authentication separately; use Pangolin itself to edit them.

In **Edge & AI**, review Workers version traffic and Pages deployment stages. Retry a failed Pages deployment only after reading the confirmation. The provider can accept a retry before the deployment starts.

AI Gateway shows today’s request count, gateway response cache hit rate and total tokens from sampled Cloudflare GraphQL analytics (UTC). The Legacy Logs panel reports separate samples for the current page and does not open individual prompt or response bodies. Newer Gateway accounts may use [Workers Logs](https://developers.cloudflare.com/ai-gateway/observability/logging/); check the Cloudflare dashboard when the legacy panel has no data. A route with a fallback branch does not indicate whether the provider is currently reachable.

The **Workers AI** console can send one text input to BGE or one WAV file up to 2 MiB to Whisper. Review the input and confirm before it goes to Cloudflare. Demo returns fixed examples. The 10,000 free Neurons reset at 00:00 UTC. CFDeck estimates the remaining amount from today's Workers AI analytics when the account exposes them. Analytics can lag; confirm billing in the Cloudflare dashboard. If analytics are unavailable, you can record today's dashboard value on this device. CFDeck labels the manual value and clears it from view at the next UTC day.

On Android, use the system **Share** menu and choose **CFDeck**. Pick a shared file under **Tools**, then review the destination before uploading it in Live. The app accepts up to four files of 16 MiB each and discards pending copies after 15 minutes. Use the Network tab to reach both private network devices and DNS. Swipe left on a Tailnet device to copy its first IP, or on an R2 object to copy its configured public link. Swipe right on an editable DNS record to toggle Cloudflare proxy; the visible buttons perform the same actions.

## When a panel has no data

“No resources,” “permission denied,” “last observed,” and “unavailable” are distinct states. Check the profile, service URL, scope and date range before changing credentials. A disabled Pangolin API or unsupported metrics dataset should leave other providers usable. An account ID and email cannot authenticate a Cloudflare API Token request. Delete or rotate a compromised key at its provider; removing a local profile alone cannot revoke it.
