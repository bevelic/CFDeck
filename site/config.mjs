// 宣传站配置。切换正式发布状态前，请确认 GitHub Release 的四个安装包均可下载。
export default {
  name: 'CFDeck',
  url: 'https://cfdeck.bevelic.dev',
  repository: 'bevelic/CFDeck',
  defaultLocale: 'zh-CN',
  release: {
    version: '1.2.2', // 指向已发布并验证过的 GitHub Release。
    status: 'published', // preview | published
  },
  screens: [
    { id: 'overview', image: 'overview-demo.webp' },
    { id: 'domains', image: 'domains-demo.webp' },
    { id: 'network', image: 'network-demo.webp' },
  ],
  integrations: {
    cloudflare: ['DNS', 'Tunnel', 'Access', 'R2', 'Email Routing', 'Workers', 'Pages', 'AI Gateway', 'Workers AI'],
    extensions: ['Tailscale', 'Headscale', 'Pangolin', 'Resend'],
  },
  platforms: [
    { id: 'macos', architecture: 'Apple Silicon · arm64', packages: [{ type: 'DMG', suffix: 'macos-arm64.dmg' }] },
    { id: 'windows', architecture: 'Windows 11 · x64', packages: [{ type: 'MSI', suffix: 'windows-x64.msi' }, { type: 'EXE', suffix: 'windows-x64.exe' }] },
    { id: 'android', architecture: 'Android · arm64-v8a', packages: [{ type: 'APK', suffix: 'android-arm64-v8a.apk' }] },
  ],
}
