<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck logo"></p>

# CFDeck

[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) [![CI](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml/badge.svg)](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml)

[Website](https://cfdeck.bevelic.dev/en/) · [简体中文](README.zh-CN.md) · [Getting started](docs/getting-started.md) · [Token permissions](docs/token-permissions.md) · [Development](docs/development.md)

CFDeck is an open-source app for everyday Cloudflare work. Manage DNS, Tunnel, Access, R2, and Email Routing in one workspace. Review Workers and Pages deployments and check AI Gateway and Workers AI usage in the same app.

Enter your Cloudflare account ID once. Use one API token across products, or assign dedicated tokens to selected features. Add R2 object access under Cloudflare in Settings. Tailscale, Headscale, Pangolin, and Resend are optional connections. CFDeck is an independent project.

| Area | What you can do |
|---|---|
| Overview | Domain expirations, connected nodes and tunnels, gateway cache and token usage, R2 storage, and Workers AI allowance with a visible data source. |
| Domains | Search record names across the selected account’s zones, edit DNS and proxy status, review certificate and domain expiry, and manage Bulk Redirects. Use the command palette to search across profiles. |
| Network | Create, rename and safely delete Cloudflare Tunnels. Manage remote hostnames, move private routes between tunnels, and configure virtual networks. Manage self-hosted Access apps and policies, Tailnet devices and routes, and public HTTP resources and backends in Pangolin. |
| Tools | Upload, download, copy or delete R2 objects, manage buckets and email forwarding, and send or schedule messages with Resend. |
| Edge & AI | Inspect and roll back Workers or Pages deployments, browse Workers AI models, and view AI Gateway analytics, cache settings and route history. |

The app defaults to Simplified Chinese. Choose **设置 → 界面语言 → English** to switch. On macOS, **⌘,** opens Settings and **⌘K** opens search. Windows uses **Ctrl+,** and **Ctrl+K**. Android provides four tabs and receives files from the system share sheet for review.

| Supported platform | Package |
|---|---|
| macOS Apple Silicon (arm64) | DMG |
| Windows 11 x64 | MSI or EXE |
| Android arm64-v8a | Signed APK |

See the [installation guide](docs/getting-started.md) for official release assets and the [development guide](docs/development.md) to build from source.

The macOS build uses ad hoc signing without notarization, Windows installers are unsigned, and the Android APK is signed with the CFDeck project key. Desktop installers may show a system warning.

CFDeck encrypts saved tokens on your device and needs no separate login or app passphrase. On macOS, the key is stored in a private local file to avoid recurring Keychain prompts. For details, see [Token permissions](docs/token-permissions.md) and [Getting started](docs/getting-started.md). Keep using your existing clients to connect to a VPN or edit Workers source code.

[Contributing](CONTRIBUTING.md) · [Release process](docs/releasing.md) · [Security reports](SECURITY.md) · [MIT license](LICENSE)
