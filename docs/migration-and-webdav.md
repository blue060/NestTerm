# 0.19.0 发布后修订

对照 Termora b499667 的 SettingsOptionsPane.kt、NewHostTree.kt、WebDAVSyncer.kt、SafetySyncer.kt 和 Laf.kt。未连接用户服务器或使用真实凭据。

- 设置 → 同步 → 从 Termora 导入。支持本地 JSON、密码保护 JSON 和六列 CSV（Folders、Label、Hostname、Port、Username、Protocol），文件不超过 8 MiB，每次最多 1000 台。按主机、端口和用户名去重。只读入连接地址、名称、用户名和分组，不迁移密码、指纹、私钥、代理或脚本。Termora 云端 Hosts 字段不是本地导出格式。
- WebDAV 仅使用应用密码。目录以 / 结尾时追加 NestTerm.bin。若 PUT 缺少强 ETag，则回读比对内容，并尝试从 GET 获取版本。缺少强 ETag 时不自动覆盖。提供认证、跳转、首次下载和目录不存在的错误提示。
- 校正 21 套主题的基础颜色及 Night Owl 界面文字。Windows 圆润和系统字体移除幼圆优先回退，新配置默认常规字重。
- 公开版前端 32 项通过，Rust 15 项通过、9 项忽略。模拟覆盖加密文件及错误密码、CSV、嵌套目录、凭据排除、目录上传回读和 412 冲突。macOS 应用构建及签名完整性、隔离 WebKit desktop 回归通过。未验证用户实际 WebDAV 服务或 Windows 实机显示。
