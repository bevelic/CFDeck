<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck logo"></p>

# CFDeck

[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) ![Stage: design review](https://img.shields.io/badge/stage-development-555)

[简体中文](README.zh-CN.md) · [Getting started](docs/getting-started.md) · [Token permissions](docs/token-permissions.md) · [Development](docs/development.md)

CFDeck is a planned desktop and Android control panel for people who run their own infrastructure. Check which domain expires next, which tunnel lost its connector, or whether an AI gateway served requests from cache. From the same account view, edit one DNS record, publish an image to R2, or create a forwarding alias.

**Status: development.** You can build the desktop Demo from source. Live connectors and release installers are in development.

| Area | Planned interaction |
|---|---|
| Overview | Domain expirations, connected nodes and tunnels, gateway cache and token usage, R2 storage, and Workers AI allowance with a visible data source. |
| Domains | Search across configured accounts; edit DNS records and proxy state; inspect certificates, registration dates and account redirect lists. |
| Network | Inspect Tailscale or Headscale devices, advertised and approved routes, Cloudflare Tunnel and Access, and a self-hosted Pangolin instance. |
| Tools | Upload and browse R2 objects, copy a Markdown link, route a random email alias, or send a test email via Resend. |
| Edge & AI | Inspect Workers and Pages deployments, check gateway logs and try a supported embedding or transcription model. |

**Try it without credentials.** The first-run Demo uses fictional data and locally simulated actions. A good first exercise will be to change the proxy state of a demo record, inspect the result, then reset the workspace. Live profiles will be separate; an unavailable API must never be reported as a successful demo operation.

The interface starts in Simplified Chinese. Choose **设置 → 界面语言 → English** to switch; CFDeck remembers the choice on this device.

**Installation target.** The v1.0.0 targets are macOS on Apple Silicon (arm64, DMG), Windows 11 x64 (MSI and EXE), and Android arm64-v8a (signed APK). The [installation guide](docs/getting-started.md) explains how to identify the correct artifact once it exists.

**Credential design.** Secrets belong in an encrypted vault on the device. Each connector should request only what its enabled operations need. Some providers do not offer read-only keys for all views; the [permissions guide](docs/token-permissions.md) identifies those cases. CFDeck will not establish VPN connections or edit Workers source code.

[Contributing](CONTRIBUTING.md) · [Security reports](SECURITY.md) · [MIT license](LICENSE)
