# Termora 功能对照 · NestTerm 0.11.0

参考本地源码 f0acbb4。表中路径未注明前缀时相对 src/main/kotlin/app/termora。核对范围为主窗口、会话、文件、个人工具和内置插件入口。未逐项运行所有上游插件。标记“部分”表示已经能完成一部分操作，边界见右栏。

| 项目 | 上游依据 | 本版状态与差距 |
| --- | --- | --- |
| 主窗口与工作区 | TermoraFrameManager.kt、TerminalTabbedManager.kt | 部分。初始尺寸 1280 × 800、标签恢复、双分屏及拖动调整。未恢复上次窗口位置或任意嵌套分屏。 |
| 顶栏 | TermoraToolbarModel.kt、CustomizeToolBarDialog.kt | 部分。九项入口，支持隐藏七项，保留搜索和设置。未支持任意排序。 |
| 全局操作 | findeverywhere、MacroFindEverywhereProvider.kt | 部分。按主机、分组、地址、会话和工具查找。未按保存的宏名称检索。 |
| 主机 | Host.kt、NewHostDialogV2.kt、tag | 部分。多级分组、搜索、收藏、备注、复制、测试连接。缺独立多标签、手动主机排序和多账户所有权。 |
| SSH 与认证 | Host.kt、keyboardinteractive | 部分。密码、私钥、钥匙串、指纹校验。缺交互式多步骤认证。 |
| 跳板、代理 | Host.kt 的 jumpHosts、Proxy | 部分。一个跳板或无认证 HTTP CONNECT，缺多跳链及代理认证。 |
| 隧道与 X11 | Host.kt 的 TunnelingType、x11 | 部分。每个终端一条本地监听，可停止。缺远程、动态转发和 X11。 |
| 会话选项 | Host.kt 的 Options、LoginScriptPanel.kt | 部分。保活、重连、回滚行数和远程起始目录。缺主机级编码、环境变量、启动命令及按提示应答的登录脚本。 |
| 本地与串口 | PtyConnectorFactory.kt、Host.kt 的 SerialComm | 部分。默认 Shell 使用 PTY，支持系统枚举串口及波特率。串口固定 8N1、无流控。 |
| 传输与编辑 | transfer、BookmarksDialog.kt、TransportEditFileExtension.kt | 部分。双栏、拖放、队列、续传、目录、权限、内置文本编辑。缺目录书签管理与外部编辑器联动。 |
| 同步服务 | account 下的 PushService、PullService | 未接入上游账户服务，未实现团队共享和变更推送。 |
| 同步提供方 | plugins/sync 的 SyncConfig.kt、WebDAVSyncer.kt | 部分。手动 HTTPS WebDAV，独立文件格式。缺 GitHub、GitLab、Gitee 和变更自动同步。 |
| 同步范围 | plugins/sync 的 SyncRange | 部分。地址簿和高亮规则可合并。不同步密钥、凭据、宏、快捷键和代码片段，不传播删除。 |
| 宏 | macro 下的 MacroPtyConnector、MacroManager、MacroPlaybackAction | 可录制、检查、命名、保存、删除、调速和回放。绑定当前终端，不录制其他会话的输入，不依据服务器响应自动推进。 |
| 密钥 | keymgr 下的 KeyManagerPanel、SSHCopyIdDialog | 部分。生成加密 OpenSSH 私钥、展示指纹、复制公钥、引用已有路径、删除未关联密钥。缺直接部署公钥和密钥格式转换。 |
| 高亮 | highlight 下的 KeywordHighlight、KeywordHighlightPaintListener | 部分。多规则、正则、大小写、前背景色、优先级与开关。缺规则集分组、粗体、斜体、删除线与下划线。 |
| 日志 | tlog 下的 TerminalLoggerAction、LogViewerTerminalTab | 部分。手动开启内存记录。缺持久日志与独立日志回看标签。 |
| 片段和多会话 | snippet 下的 SnippetTree、actions 下的 MultipleAction | 部分。保存单行片段、选择多个终端发送。缺分组片段树。 |
| 键盘 | keymap | 部分。提供快捷键与说明，缺自定义映射和导入导出。 |
| 附加协议与插件 | plugins 下的 ftp、s3、vnc、webdav、oss、obs、cos | 未实现对应文件管理或远程桌面插件。本版 WebDAV 仅用于同步地址簿和规则。 |

## 建议的后续验证顺序

1. 用测试 WebDAV 服务实测 TLS、应用密码、跨设备合并和并发冲突。再决定是否加入自动同步与删除记录。
2. 在 Windows WebView2 实机验证系统拖放、输入法、按键录制及 ConPTY，在 Linux 验证桌面密钥服务。
3. 先验证多因素交互与断线时宏停止的边界，再补多跳、其他转发类型、主机级终端选项与快捷键编辑。
