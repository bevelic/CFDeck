export const languages = ['zh-CN', 'en'] as const
export type Language = typeof languages[number]
export const languageKey = 'cfdeck.locale'
export const defaultLanguage: Language = 'zh-CN'

export function preferredLanguage(storage?: Pick<Storage, 'getItem'>): Language {
  try {
    return storage?.getItem(languageKey) === 'en' ? 'en' : defaultLanguage
  } catch {
    return defaultLanguage
  }
}

const zh: Record<string, string> = {
  'Overview': '概览', 'Domains': '域名', 'Network': '网络', 'Tools': '工具', 'Edge & AI': '边缘与 AI',
  'Infrastructure overview': '基础设施概览', 'A single view of your domains, network and edge workloads.': '在一个工作区查看域名、网络与边缘服务。',
  'Domains & DNS': '域名与 DNS', 'Explore zones and review their routing configuration.': '查看域名和流量路由配置。',
  'Private network': '私有网络', 'Separate reachability, connections and route approval.': '查看设备连接、隧道状态和路由授权。',
  'Work with object storage and forwarding aliases.': '管理对象存储和邮件转发别名。',
  'Follow deployed services and observe gateway traffic.': '查看部署状态和网关流量。',
  'Workspace settings': '工作区设置', 'Manage workspace mode, accounts and app preferences.': '管理工作模式、账号和应用偏好。',
  'Navigate': '导航', 'Control panel': '控制面板', 'Workspace': '工作区', 'Settings': '设置',
  'Local demo workspace': '本地演示工作区', 'Live workspace': '真实工作区',
  'Open command palette': '打开命令面板', 'Find anything': '搜索页面或域名', 'Demo': '演示', 'Live': '真实',
  'Sample workspace': '演示工作区', 'Personal workspace': '个人工作区', 'Workspace mode': '工作区模式',
  'Demo actions only modify synthetic data in this window.': '演示操作只会修改当前窗口的虚构数据。',
  'Open Demo': '进入演示', 'Open Live': '使用真实账号', 'Reset Demo': '重置演示', 'Demo workspace reset': '演示工作区已重置',
  'Next domain expiry': '最近域名到期', 'days': '天', 'Tailnet devices': '组网设备', '/ 4 online': '/ 4 在线',
  'Control connection': '控制面连接', 'Tunnel connections': '隧道连接', 'active': '活跃',
  '1 disconnected connector': '1 个连接器已断开', 'Gateway cache hit': '网关缓存命中率', 'Today · UTC': '今日 · UTC',
  'Tokens today': '今日 Token 用量', 'Input + output · UTC': '输入与输出合计 · UTC',
  'R2 storage': 'R2 存储占用', 'Standard storage snapshot': '标准存储快照',
  'Workers AI allowance': 'Workers AI 额度', 'Sample remaining today · UTC': '今日剩余示例 · UTC',
  'Explore without connecting an account.': '无需账号即可体验。', 'The values and changes in this workspace are local examples.': '此工作区的数据和操作都是本地示例。',
  'Try DNS': '体验 DNS', 'DNS records': 'DNS 记录', 'SYNTHETIC': '虚构数据', 'Zone': '域名', 'Auto': '自动',
  'Proxied': '已代理', 'DNS only': '仅 DNS', 'Demo DNS updated': '演示 DNS 已更新', 'control connected': '已连接控制面',
  'Copy IP': '复制 IP', 'advertises an exit route': '已宣告出口路由', 'Revoke route': '撤销路由批准', 'Approve route': '批准路由',
  '2 connected · 1 disconnected': '2 个已连接 · 1 个已断开', 'Degraded': '部分异常',
  'R2 objects': 'R2 对象', 'Drop files or select files': '拖放或选择文件', 'bytes': '字节',
  'Copy sample link': '复制示例链接', 'Remove': '移除', 'Forwarding aliases': '转发别名', 'Alias prefix': '别名前缀',
  'Generate alias': '生成别名', 'Demo alias created': '演示别名已生成', 'Copy': '复制',
  'Deployments': '部署', 'Pages · production · deployed': 'Pages · 生产 · 已部署', 'Success': '成功',
  'Gateway requests': '网关请求', 'TODAY / UTC': '今日 / UTC', '84,200 tokens · 72.4% cached · sample aggregates': '84,200 Token · 缓存命中 72.4% · 示例统计',
  'Mobile workspace': '移动工作区', 'Command palette': '命令面板', 'Find a page or domain': '查找页面或域名',
  'Search commands': '搜索命令', 'Search pages or domains…': '搜索页面或域名…', 'Close palette': '关闭命令面板', 'No matching commands.': '没有匹配的命令。',
  'Copied to clipboard': '已复制到剪贴板', 'Clipboard is unavailable in this window': '此窗口无法访问剪贴板',
  'Simulated upload · {count} file(s)': '模拟上传 · {count} 个文件',
  'Interface language': '界面语言', 'This preference applies to this device.': '语言偏好仅保存在当前设备。',
  'Cloudflare account ID': 'Cloudflare 账户 ID', 'Tailnet (use - for your default tailnet)': 'Tailnet（默认网络填 -）',
  'Instance label (optional)': '实例标签（可选）', 'Organization ID': '组织 ID', 'Sending domain (optional)': '发信域名（可选）',
  'Provider credentials': '供应商凭证', 'Local vault': '本地凭证库', 'Provider': '服务商',
  'Start with the smallest read permission. Save a separate profile for another account.': '先使用最小只读权限。其他账号请建立独立配置。',
  'HTTPS origin': 'HTTPS 源地址', 'Access key ID': '访问密钥 ID', 'Secret access key': '访问密钥 Secret', 'API credential': 'API 凭证',
  'Allow explicitly confirmed writes': '允许明确确认后的写入', 'Save credential': '保存凭证', 'Configured': '已配置',
  'Writes enabled': '已授权写入', 'Read only in CFDeck': 'CFDeck 内只读', 'Disconnect': '断开连接',
  'Network proxy': '网络代理', 'Per profile': '按配置', 'Connection': '连接方式', 'System settings': '系统设置',
  'Direct connection': '直连', 'HTTP / SOCKS5 proxy': 'HTTP / SOCKS5 代理', 'Proxy URL': '代理地址',
  'Username (optional)': '用户名（可选）', 'Password (optional)': '密码（可选）', 'Save proxy': '保存代理',
  'Verify connections': '验证连接', 'Run checks': '开始检查',
  'Checks read one resource per connector and never change provider state. A sending-only mail key can reject this read check.': '检查只读取供应商资源，不写入。仅发信的邮件密钥可能无法通过此只读检查。',
  'Read check passed': '通过只读检查', 'Unavailable': '不可用', 'Remove profile': '移除配置',
  'Remove local credentials for this profile. It does not revoke tokens at their issuer.': '清除当前配置的本地凭证。供应商处的 Token 不会被撤销。',
  'Confirm removal': '确认移除', 'Keep profile': '保留配置', 'Return to Demo': '返回演示', 'Credential vault': '凭证库',
  'Live requires the native app': '真实模式需要原生应用', 'Browser preview': '浏览器预览',
  'loading': '检查中', 'locked': '已锁定', 'unlocked': '已解锁', 'Checking vault…': '正在检查凭证库…',
  'Unlock your encrypted credentials.': '解锁加密凭证库。',
  'Create a passphrase of at least 12 characters. It cannot be recovered.': '设置至少 12 个字符的口令。忘记后无法找回。',
  'Vault passphrase': '凭证库口令', 'Unlock vault': '解锁凭证库', 'Create vault': '创建凭证库',
  'Profile': '配置', 'Lock': '锁定', 'New profile': '新配置', 'Create profile': '创建配置', 'Create a profile': '创建一个配置',
  'Manage and verify credentials in settings. This panel has no connected data feed yet.': '可在设置管理并验证凭证。此页面尚未接入真实数据。',
  'Add provider credentials to an encrypted local profile.': '将供应商凭证加入本地加密配置。', 'Profile settings': '配置设置',
  'CFDeck could not complete the operation.': 'CFDeck 无法完成此操作。',
  'The provider rejected the credential.': '供应商拒绝了该凭证。', 'The credential cannot access this resource.': '此凭证无权访问该资源。',
  'The resource or operation was not found.': '未找到资源或操作。', 'The resource changed or already exists.': '资源已变化或已存在。',
  'The provider has limited these requests.': '供应商已限制请求。', 'The provider could not process the request.': '供应商无法处理请求。',
  'The provider rejected this request.': '供应商拒绝了请求。', 'The local operation could not be completed.': '无法完成本地操作。',
  'Unlock the local vault to continue.': '请解锁本地凭证库后继续。',
  'Check the credential and resource values.': '请检查凭证和资源标识。',
  'Enter the 32-character Cloudflare account ID.': '请输入 32 个字符的 Cloudflare 账户 ID。',
  'Enter the tailnet or organization identifier.': '请输入 Tailnet 或组织 ID。', 'Enter the R2 access key ID.': '请输入 R2 访问密钥 ID。',
  'Use an HTTPS origin without a path, query or credentials.': '请输入不含路径、查询参数或凭证的 HTTPS 源地址。',
  'An identifier is empty or invalid.': '标识为空或无效。', 'Enter an HTTP or SOCKS5 proxy URL with an explicit port.': '请输入带端口的 HTTP 或 SOCKS5 代理地址。',
  'The network client could not be initialized.': '无法初始化网络客户端。', 'The provider did not respond in time.': '供应商响应超时。',
  'Check the network, proxy and TLS settings.': '请检查网络、代理和 TLS 设置。',
  'The provider response exceeded the size limit.': '供应商的响应超过大小限制。', 'The provider returned an unexpected response.': '供应商返回了无法识别的响应。',
  'Cloudflare returned an unsuccessful API result.': 'Cloudflare 报告 API 操作失败。', 'Cloudflare returned an unexpected result.': 'Cloudflare 返回了无法识别的结果。',
  'The vault is already open in another CFDeck process.': '另一个 CFDeck 进程已打开凭证库。',
  'Use a vault passphrase of at least 12 characters and at most 512 bytes.': '请使用至少 12 个字符、最多 512 字节的口令。',
  'The vault file exceeds the size limit.': '凭证库文件超过大小限制。',
  'Enter a profile name between 1 and 80 characters.': '请输入 1 至 80 个字符的配置名。',
  'This vault already holds 35 profiles.': '此凭证库已保存 35 个配置。',
  'The selected profile is no longer in this vault.': '凭证库中已找不到当前配置。',
  'The vault salt is invalid.': '凭证库的 salt 无效。', 'The salt for this vault is missing.': '缺少此凭证库的 salt。',
  'Wrong passphrase or damaged vault.': '口令错误，或凭证库已损坏。',
  'R2 requires a bucket-level S3 check.': 'R2 需要针对存储桶验证 S3 访问。',
}

export function translate(language: Language, key: string, values?: Record<string, string | number>) {
  const text = language === 'zh-CN' && Object.prototype.hasOwnProperty.call(zh, key) ? zh[key] : key
  return values ? text.replace(/\{([^}]+)\}/g, (fragment, name: string) => String(values[name] ?? fragment)) : text
}
