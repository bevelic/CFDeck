<p align="center"><img src="logo.jpeg" width="112" height="112" alt="CFDeck 项目标志"></p>

# CFDeck

[![许可证：MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE) ![阶段：开发中](https://img.shields.io/badge/stage-development-555)

[English](README.md) · [安装与上手](docs/getting-started.md) · [Token 权限](docs/token-permissions.md) · [开发指南](docs/development.md)

CFDeck 面向管理个人域名、云资源和自建服务的开发者。打开总览就能知道哪些域名临近到期、哪个隧道失去连接、AI 请求用了多少 token；需要处理时，从同一账号视图进入 DNS、图床或邮件路由。

**当前处于开发阶段。** 可以从源码运行桌面 Demo。真实服务接入及正式安装包仍在开发中。

| 页面 | 计划支持的操作 |
|---|---|
| 概览 | 查域名到期日、在线节点与隧道、网关命中率和 token 用量、R2 占用及 Workers AI 额度；区分已验证数据和未知值。 |
| 域名 | 跨账号搜索域名和记录，编辑 DNS 与代理状态，查看证书和注册期限，管理账户级重定向。 |
| 网络 | 看 Tailscale/Headscale 设备及路由授权、Cloudflare Tunnel 与 Access、自建 Pangolin 的站点和资源。 |
| 工具 | 上传和浏览 R2 对象、复制 Markdown 链接，生成邮件别名，通过 Resend 发测试邮件。 |
| 边缘与 AI | 看 Workers/Pages 的部署、网关日志，试用支持的向量化和语音转写模型。 |

**无凭证体验。** Demo 使用虚构数据，可先切换一条示例记录的代理状态，查看结果，再重置工作区。真实账号会使用独立配置；断网或无权限时必须如实显示。

首次启动默认显示简体中文。可在「设置 → 界面语言」选择 English，应用会在当前设备记住选择。

**安装目标。** v1.0.0 面向 macOS Apple Silicon（arm64，DMG）、Windows 11 x64（MSI 和 EXE）以及 Android arm64-v8a（签名 APK）。发布后按[安装指南](docs/getting-started.md)选择对应文件。

**凭证设计。** 密钥保存在本机加密库，按功能启用最低权限。供应商无法提供细粒度只读 key 的情形列在[权限指南](docs/token-permissions.md)。CFDeck 不建立 VPN 连接，也不编辑 Workers 源码。

[参与贡献](CONTRIBUTING.md) · [安全问题报告](SECURITY.md) · [MIT 许可证](LICENSE)
