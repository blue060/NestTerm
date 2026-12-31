# 0.19.1 发布后修订

- Termora 导入新增可选的 SSH 密码迁移。仅处理 Password 类型。未验证指纹时暂存于系统凭据库，实际连接核对指纹并认证成功后绑定到该指纹。地址簿、日志和同步数据不导出登录密码。重复导入可补齐密码，已有保存记录不覆盖。
- WebDAV 主操作改为同步、导出、导入。首次 GET 404 使用条件创建，已有数据三方合并，冲突与删除需确认。手动预览和上传保留在高级选项中。
- 去除主机首字母色块，调整深色主题的文字和面板对比度。没有在 Windows 实机上进行像素比对。
- 前端 35 项通过，Rust 15 项通过、9 项默认忽略。另运行隔离 SSH/SFTP 与系统凭据测试，使用随机测试 ID 和回环地址。macOS 构建和签名完整性检查通过。WebKit desktop 首次超时，重跑通过，未确认超时原因。未连接用户的 WebDAV 服务。

## 0.19.0 发布后修订

对照 Termora b499667 的 SettingsOptionsPane.kt、NewHostTree.kt、WebDAVSyncer.kt、SafetySyncer.kt 和 Laf.kt。未连接用户服务器或使用真实凭据。

- 设置 → 同步 → 从 Termora 导入。支持本地 JSON、密码保护 JSON 和六列 CSV（Folders、Label、Hostname、Port、Username、Protocol），文件不超过 8 MiB，每次最多 1000 台。按主机、端口和用户名去重。只读入连接地址、名称、用户名和分组，不迁移密码、指纹、私钥、代理或脚本。Termora 云端 Hosts 字段不是本地导出格式。
- WebDAV 仅使用应用密码。目录以 / 结尾时追加 NestTerm.bin。若 PUT 缺少强 ETag，则回读比对内容，并尝试从 GET 获取版本。缺少强 ETag 时不自动覆盖。提供认证、跳转、首次下载和目录不存在的错误提示。
- 校正 21 套主题的基础颜色及 Night Owl 界面文字。Windows 圆润和系统字体移除幼圆优先回退，新配置默认常规字重。
- 公开版前端 32 项通过，Rust 15 项通过、9 项忽略。模拟覆盖加密文件及错误密码、CSV、嵌套目录、凭据排除、目录上传回读和 412 冲突。macOS 应用构建及签名完整性、隔离 WebKit desktop 回归通过。未验证用户实际 WebDAV 服务或 Windows 实机显示。
