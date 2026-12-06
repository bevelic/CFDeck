<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck logo"></p>

# CFDeck

[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) [![CI](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml/badge.svg)](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml)

[Website](https://cfdeck.bevelic.dev/en/) · [简体中文](README.zh-CN.md) · [Getting started](docs/getting-started.md) · [Token permissions](docs/token-permissions.md) · [Development](docs/development.md)

CFDeck is a desktop and Android control panel for personal infrastructure. Check the next domain expiry or a disconnected tunnel, then search for a DNS record, upload a file to R2, or create an email forwarding alias.

**Try it without credentials.** The app opens a local Demo with fictional data. Search for `harbor.example`, toggle a DNS record's proxy, or simulate an R2 upload. Reset the Demo from Settings. Live mode uses separate profiles.

| Area | What you can do |
|---|---|
| Overview | Domain expirations, connected nodes and tunnels, gateway cache and token usage, R2 storage, and Workers AI allowance with a visible data source. |
| Domains | Search across profiles, edit DNS and proxy state, inspect certificates and expiry dates, manage Bulk Redirects. |
| Network | Inspect Tailscale or Headscale devices and approve advertised exit routes. Check Cloudflare Tunnel, Access policies, and Pangolin sites and resources. |
| Tools | Browse and upload R2 objects, manage bucket custom domains, copy Markdown links, route email aliases, and send test mail through Resend. |
| Edge & AI | Inspect Workers and Pages deployments, review AI Gateway analytics and legacy log metadata, run BGE embeddings or Whisper transcription, and estimate Workers AI allowance. |

The app defaults to Simplified Chinese. Choose **设置 → 界面语言 → English** to switch. On macOS, **⌘,** opens Settings and **⌘K** opens search. Windows uses **Ctrl+,** and **Ctrl+K**. Android provides four tabs and receives files from the system share sheet for review.

| Supported platform | Package |
|---|---|
| macOS Apple Silicon (arm64) | DMG |
| Windows 11 x64 | MSI or EXE |
| Android arm64-v8a | Signed APK |

See the [installation guide](docs/getting-started.md) for official release assets and the [development guide](docs/development.md) to build from source.

The macOS build uses ad hoc signing without notarization, Windows installers are unsigned, and the Android APK is signed with the CFDeck project key. Desktop installers may show a system warning.

Live credentials stay in an encrypted vault on the device. Writes require permission in CFDeck and the applicable provider scope. See [Token permissions](docs/token-permissions.md) for the scope of each connector and [Getting started](docs/getting-started.md) for limits such as Workers Logs and R2 multipart recovery. CFDeck manages resources through APIs; VPN connections and Workers editing stay in their existing tools.

[Contributing](CONTRIBUTING.md) · [Release process](docs/releasing.md) · [Security reports](SECURITY.md) · [MIT license](LICENSE)
