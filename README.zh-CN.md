<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck 项目标志"></p>

# CFDeck

[![许可证：MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) [![CI](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml/badge.svg)](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml)

[官网](https://cfdeck.bevelic.dev/) · [English](README.md) · [安装与上手](docs/getting-started.md) · [Token 权限](docs/token-permissions.md) · [开发指南](docs/development.md)

CFDeck 是一个开源的 Cloudflare 常用功能聚合平台。你可以在同一个工作区管理 DNS、Tunnel、Access、R2 和邮件路由，也能查看 Workers、Pages 部署，以及 AI Gateway 和 Workers AI 的用量。

Cloudflare 账户 ID 只需填一次。可以用一个 API Token 管理多个产品，也能按功能分配专用 Token。R2 文件访问的 S3 密钥同样在 Cloudflare 设置下添加；Tailscale、Headscale、Pangolin 和 Resend 按需连接。CFDeck 是独立开源项目。

| 页面 | 可用操作 |
|---|---|
| 概览 | 查域名到期日、在线节点与隧道、网关命中率和 token 用量、R2 占用及 Workers AI 额度；区分已验证数据和未知值。 |
| 域名 | 在当前账号的全部域名中搜索记录，直接编辑 DNS 和代理状态，查看证书与域名到期日，管理批量重定向。命令面板也可跨账号搜索。 |
| 网络 | 创建、改名和安全删除 Cloudflare Tunnel，管理远程主机名，在隧道之间迁移私网路由，管理虚拟网络。管理自托管 Access 应用和策略、组网设备和路由，以及 Pangolin 公开 HTTP 资源和后端。 |
| 工具 | 上传、下载、复制或删除 R2 对象，管理存储桶和邮件转发，通过 Resend 发送或定时发送邮件。 |
| 边缘与 AI | 查看和回滚 Workers、Pages 部署，浏览 Workers AI 模型，查看 AI Gateway 指标、缓存设置和路由历史。 |

应用默认使用简体中文，在「设置 → 界面语言」可切换 English。macOS 用 **⌘,** 打开设置、**⌘K** 打开命令面板；Windows 对应 **Ctrl+,** 和 **Ctrl+K**。Android 提供底部四栏，可从系统分享菜单接收文件，确认后再上传。

| 支持平台 | 安装包 |
|---|---|
| macOS Apple Silicon（arm64） | DMG |
| Windows 11 x64 | MSI 或 EXE |
| Android arm64-v8a | 签名 APK |

从 [安装指南](docs/getting-started.md) 选择正式发布的安装包，或按 [开发指南](docs/development.md) 从源码构建。

macOS 版使用 ad hoc 签名且未公证，Windows 安装包未签名，Android APK 使用项目密钥签名；桌面端首次安装可能出现系统提示。

Token 加密保存在本机，无需单独注册或设置口令。macOS 将密钥保存在仅当前用户可读写的本地文件中，日常启动无需访问钥匙串。接入方法见 [Token 权限指南](docs/token-permissions.md) 和 [安装与上手](docs/getting-started.md)。VPN 连接和 Workers 源码编辑继续使用原有工具。

[参与贡献](CONTRIBUTING.md) · [发布流程](docs/releasing.md) · [安全问题报告](SECURITY.md) · [MIT 许可证](LICENSE)
