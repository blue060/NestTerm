# NestTerm 0.17.0 · macOS 凭据与签名

## 上游对照

本机 Termora f0acbb4 的 Host.kt 定义了 Authentication 的密码字段。HostManager.addHost 把主机序列化为 DataType.Host，DataEntity.data 使用 AES_256_PBE_GCM 加密列，DatabaseSecret 从同库 UnsafeSettingEntity 保存或读取随机生成的数据库口令和盐。对照 plugin/internal/ssh/SshClients.kt 的主机密钥校验，普通保存主机的数据读取链路没有调用 macOS 登录钥匙串。这解释了为什么该路径没有同类钥匙串提示。并未审计 Termora 的所有插件和安装方式。

NestTerm 保留系统钥匙串。只在主机与指纹匹配后读取该主机凭据。跳板机按各自指纹认证，代理密码用于建立隧道，单独按代理身份索引。未将服务器密码写入本地数据库、前端存储、云快照或日志。

## 本版变化

- 已保存主机带有固定指纹且有已保存凭据或私钥时，直接调用 authenticate。Rust 在真正的 SSH 握手中核对指纹，省掉单独的 probe，减少跳板机与代理重复认证。未记录指纹时仍先展示指纹。指纹改变时拒绝连接，普通认证失败才回到手动输入。支持 SSH 与 SFTP。
- 新建或编辑主机输入密码或私钥口令后，可选「验证并保存主机与凭据」。首次连接须核对指纹。SSH 认证成功后保存，SFTP 主机还须成功打开 SFTP 子系统。「测试连接」仍不保存密码。若同时修改已有凭据主机的连接身份，先保存连接设置，再保存新凭据。
- 「偏好设置 → 安全」可按名称、分组、用户名、地址搜索，查看指纹及配置的认证方式。状态来自配置，不预读钥匙串。固定版显示「本机固定签名 · 钥匙串助手」。
- 0.16.0 的签名为 ad hoc。实验中两个内容不同的测试程序即使采用同一张本地自签名证书和指定要求，禁止交互时第二版读取临时条目仍返回 -25293。没有据此修改系统信任库或扩大服务器凭据访问权限。
- 本地签名版使用固定的 Contents/Helpers/钥匙串助手。每次发布复用相同的已签名字节。主程序比对组件 SHA-256，组件通过 Security.framework 校验运行中父程序的标识及叶证书，限制两个服务名称及账号格式。秘密通过父子进程管道传递，不经命令行参数、环境变量或监听端口。读取、写入和删除共用该组件。拒绝访问时不绕过系统授权。
- 旧条目的访问权限由 macOS 保留。升级后首次使用某个旧条目时可能显示 钥匙串助手 授权，需要用户核对请求方后自行决定。一次性允许、系统钥匙串锁定、条目访问策略或组件替换都可能产生新提示。未改写用户的真实服务器条目，也没有保证永不提示。

## 本机发布

本机已初始化。使用 npm run package:mac 生成此渠道的 Apple Silicon 包。普通 npm run tauri build、开发模式和通用 CI 仍用原生 keyring 路径，不共享此本机身份。没有 Apple Developer ID，此证书仅作本地身份连续性验证，未做 Apple 公证，不作为公开发行身份。

构建资料位于 ~/Library/Application Support/构建专用目录（见脚本 VAULT），目录仅当前用户可访问。包括独立签名钥匙串、公开证书、组件及校验值。签名私钥以不可导出方式导入。构建专用解锁口令存在登录钥匙串 dev.termnest.build.local 中，已移除初始化临时条目，未为终端程序保留免确认读取权限。后续**构建签名**可能需要单独授权，应用连接服务器不使用此条目。不要将该目录打包、提交或分享。丢失签名身份或修改组件源码需重新规划授权迁移，脚本不会自动替换已有身份。

在其他构建机首次使用时，python3 scripts/package-mac.py init 生成独立本机身份，无法继承本机的用户授权。脚本需要 Xcode 命令行工具。参考 [Apple TN2206](https://developer.apple.com/library/archive/technotes/tn2206/) 和 [TN3127](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements/)。

## 验证记录

- npm test 通过 27 项 Vitest、13 项常规 Rust 和 8 项由隔离脚本启动的 Rust 测试。测试还覆盖首次核对、指纹变更、错误密码、同主机不同账号、编辑器显式保存、手动回退和单次连接。临时 SSH 测试服务有断开日志，断言通过。
- python3 scripts/package-mac.py test 使用签名 Rust 测试程序和实际组件，在回环 SSH/SFTP、随机配置 ID 和临时私钥下验证凭据保存、读取、删除及指纹拒绝。未使用真实服务器或用户保存的密码。
- tests/signing-mac.swift 的 A/B 两个程序二进制不同。相同签名下分别使用不同目录里的同一组件读写临时条目并删除，测试通过。非匹配父程序发起的访问被拒绝。未在真实 0.16 条目上实测授权迁移。
- WebKit 协议页、侧栏和压力测试使用隔离数据。安装包经过只读挂载、深度严格验签、版本和组件逐字节比对、声明文件及 DMG 校验。Vite 仍提示主包超过 500 kB。Windows 和 Linux 未实机测试。Termora 全部插件尚未覆盖。
