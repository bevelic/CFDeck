// 宣传站配置。切换正式发布状态前，请确认 GitHub Release 的四个安装包均可下载。
export default {
  name: 'CFDeck',
  url: 'https://cfdeck.bevelic.dev',
  repository: 'bevelic/CFDeck',
  defaultLocale: 'zh-CN',
  release: {
    version: null, // null 从根目录 package.json 读取；也可以填写 "1.0.0"。
    status: 'published', // preview | published
  },
  screens: [
    { id: 'overview', image: 'overview-demo.webp' },
    { id: 'domains', image: 'domains-demo.webp' },
    { id: 'network', image: 'network-demo.webp' },
  ],
  integrations: ['Cloudflare', 'R2', 'Tailscale', 'Headscale', 'Pangolin', 'Resend'],
  platforms: [
    { id: 'macos', architecture: 'Apple Silicon · arm64', packages: [{ type: 'DMG', suffix: 'macos-arm64.dmg' }] },
    { id: 'windows', architecture: 'Windows 11 · x64', packages: [{ type: 'MSI', suffix: 'windows-x64.msi' }, { type: 'EXE', suffix: 'windows-x64.exe' }] },
    { id: 'android', architecture: 'Android · arm64-v8a', packages: [{ type: 'APK', suffix: 'android-arm64-v8a.apk' }] },
  ],
}
