<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck logo"></p>

# CFDeck

[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) [![CI](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml/badge.svg)](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml)

[Website](https://cfdeck.bevelic.dev/en/) · [简体中文](README.zh-CN.md) · [Getting started](docs/getting-started.md) · [Token permissions](docs/token-permissions.md) · [Development](docs/development.md)

CFDeck is a desktop and Android control panel for personal infrastructure. Check the next domain expiry or a disconnected tunnel, then search for a DNS record, upload a file to R2, or create an email forwarding alias.

Open CFDeck and enter your Cloudflare account ID and API token. After the connection check, your domains are ready to browse. With DNS Write on the token and changes enabled in CFDeck, you can add, edit, and delete records. Add R2, Tailscale, and other services from Settings as needed.

| Area | What you can do |
|---|---|
| Overview | Domain expirations, connected nodes and tunnels, gateway cache and token usage, R2 storage, and Workers AI allowance with a visible data source. |
| Domains | Search across profiles, edit DNS records and proxy status, review certificate and registration expiry, and manage Bulk Redirects. |
| Network | Create, rename and safely delete Cloudflare Tunnels. Manage remote hostnames, move private routes between tunnels, and configure virtual networks. Review Access policies, approve Tailnet routes, and view Pangolin resources. |
| Tools | Upload or privately download R2 objects, manage bucket domains and email forwarding rules, and send or check individual messages through Resend. |
| Edge & AI | Review Workers versions and routes, manage Pages domains and production rollback, browse Workers AI models and review AI Gateway analytics. |

The app defaults to Simplified Chinese. Choose **设置 → 界面语言 → English** to switch. On macOS, **⌘,** opens Settings and **⌘K** opens search. Windows uses **Ctrl+,** and **Ctrl+K**. Android provides four tabs and receives files from the system share sheet for review.

| Supported platform | Package |
|---|---|
| macOS Apple Silicon (arm64) | DMG |
| Windows 11 x64 | MSI or EXE |
| Android arm64-v8a | Signed APK |

See the [installation guide](docs/getting-started.md) for official release assets and the [development guide](docs/development.md) to build from source.

The macOS build uses ad hoc signing without notarization, Windows installers are unsigned, and the Android APK is signed with the CFDeck project key. Desktop installers may show a system warning.

The operating system protects the key that encrypts your saved tokens. CFDeck needs no separate login or app passphrase. For details, see [Token permissions](docs/token-permissions.md) and [Getting started](docs/getting-started.md). Keep using your existing clients to connect to a VPN or edit Workers source code.

[Contributing](CONTRIBUTING.md) · [Release process](docs/releasing.md) · [Security reports](SECURITY.md) · [MIT license](LICENSE)
