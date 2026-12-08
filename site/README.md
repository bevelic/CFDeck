# CFDeck 宣传站

线上地址：[cfdeck.bevelic.dev](https://cfdeck.bevelic.dev/)。中文默认入口为 `/`，English 在 `/en/`。站点和 Tauri 应用分别构建；无需安装前端依赖即可生成宣传页。

文案统一将 CFDeck 写作 Cloudflare 常用功能的聚合平台。DNS、Tunnel、R2、邮件路由、Workers、Pages、AI 都按模块介绍。Tailscale、Headscale、Pangolin 和 Resend 放在可选接入一栏。修改功能介绍时，同步改中英文正文、页面标题和分享摘要。

```sh
node --test site/site.test.mjs
node site/build.mjs
python3 -m http.server 4174 --bind 127.0.0.1 --directory site/.output
```

打开 `http://127.0.0.1:4174` 预览。Node.js 版本以仓库根目录的 `.node-version` 为准。

| 要改什么 | 改哪里 |
| --- | --- |
| 版本、发布状态、源码地址、服务分组、平台和截图顺序 | [config.mjs](config.mjs) |
| 页面正文、搜索与分享标题、按钮文字 | [中文](content/zh-CN.json) / [English](content/en.json) |
| 截图和图标 | [assets/](assets/)；演示图用 WebP，替换时保留 1513 × 1050 的比例和尺寸，或同步调整模板中的图片尺寸。只使用 Demo 数据。 |
| 字号、色彩、留白、动效 | [assets/site.css](assets/site.css)，常用字号和区块间距在文件顶部 |
| 页面结构、截图交互及动效控制 | [render.mjs](render.mjs) / [assets/site.js](assets/site.js) |

`release.version: null` 跟随根目录的 `package.json`。也可填入明确的版本号，让官网继续展示旧版或提前展示候选版。`release.status` 为 `preview` 时只链接源码与 Releases 列表。四个安装包及 `SHA256SUMS` 都能下载后，将 `status` 改为 `published` 并确认网页版本与 Release 标签一致。安装包的后缀须与 `scripts/publish-release.sh` 所列文件名一致。

将改动推送到 `main`，GitHub Actions 的 [Website](../.github/workflows/pages.yml) 工作流会构建并部署；也可以在 Actions 手动运行。Pages 的 Source 应为 **GitHub Actions**，自定义域名在仓库的 Pages 设置中维护。只上传 `site/.output/`，不用把构建结果提交到仓库。
