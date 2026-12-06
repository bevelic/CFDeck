<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck 项目标志"></p>

# CFDeck

[![许可证：MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) [![CI](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml/badge.svg)](https://github.com/bevelic/CFDeck/actions/workflows/ci.yml)

[官网](https://cfdeck.bevelic.dev/) · [English](README.md) · [安装与上手](docs/getting-started.md) · [Token 权限](docs/token-permissions.md) · [开发指南](docs/development.md)

CFDeck 是用于管理个人域名、云资源和自建服务的桌面及 Android 应用。打开总览查看哪个域名快到期、哪个隧道断开，再进入 DNS、R2 或邮件路由处理。

**无需账号即可体验。** 首次打开进入本地 Demo。可以搜索 `harbor.example`、切换示例 DNS 的代理状态或模拟上传文件，在设置中重置演示数据。真实模式使用独立配置。

| 页面 | 可用操作 |
|---|---|
| 概览 | 查域名到期日、在线节点与隧道、网关命中率和 token 用量、R2 占用及 Workers AI 额度；区分已验证数据和未知值。 |
| 域名 | 跨配置搜索域名和记录，编辑 DNS 与代理状态，查看证书和注册期限，管理批量重定向。 |
| 网络 | 查看 Tailscale 或 Headscale 设备，审批设备通告的出口路由，查看 Cloudflare Tunnel、Access 策略及 Pangolin 资源。 |
| 工具 | 上传和浏览 R2 对象，管理存储桶自定义域名，复制 Markdown 链接，生成转发别名，通过 Resend 发测试邮件。 |
| 边缘与 AI | 查看 Workers 和 Pages 部署、AI Gateway 指标与旧版日志元数据，运行 BGE 向量化或 Whisper 转写，估算 Workers AI 额度。 |

应用默认使用简体中文，在「设置 → 界面语言」可切换 English。macOS 用 **⌘,** 打开设置、**⌘K** 打开命令面板；Windows 对应 **Ctrl+,** 和 **Ctrl+K**。Android 提供底部四栏，可从系统分享菜单接收文件，确认后再上传。

| 支持平台 | 安装包 |
|---|---|
| macOS Apple Silicon（arm64） | DMG |
| Windows 11 x64 | MSI 或 EXE |
| Android arm64-v8a | 签名 APK |

从 [安装指南](docs/getting-started.md) 选择正式发布的安装包，或按 [开发指南](docs/development.md) 从源码构建。

macOS 版使用 ad hoc 签名且未公证，Windows 安装包未签名，Android APK 使用项目密钥签名；桌面端首次安装可能出现系统提示。

真实凭证保存在本机加密库。写操作同时受 CFDeck 设置和服务商权限约束。各项权限及限制见 [Token 权限指南](docs/token-permissions.md) 和 [安装与上手](docs/getting-started.md)。VPN 连接和 Workers 源码编辑继续使用原有工具。

[参与贡献](CONTRIBUTING.md) · [发布流程](docs/releasing.md) · [安全问题报告](SECURITY.md) · [MIT 许可证](LICENSE)
