# NestTerm

NestTerm 是一款使用 Rust、Tauri 2、Vue 3、TypeScript 和 xterm.js 开发的中文 SSH 客户端。

![NestTerm 起始页](docs/nestterm-home.png)

## 连接主机

起始页按分组展示主机。点击连接，右键可编辑、重命名或删除。搜索框支持名称、地址、分组和标签，也可输入 `user@hostname:22` 回车连接。⌘K（Windows / Linux 为 Ctrl+Shift+K）聚焦搜索，Esc 清空。

- 填写密码或私钥口令后点「验证并保存凭据」，通过独立可信渠道核对首次连接的服务器指纹。只测试时请选择「测试连接」，该操作不会保存新密码。
- 保存成功后，SSH 与 SFTP 共用当前系统用户的凭据。正常解锁状态下可直接连接。系统锁定、应用签名变化、旧凭据权限和多因素认证仍可能触发提示。指纹变化会阻止自动认证。
- 连接 Linux 主机后，点击工具栏的「服务器监控」在终端下方查看指标。再次点击或关闭横条可停止采样。支持多层分屏、快捷命令、终端搜索和 SFTP 侧栏。



## 文件与同步

FTP 入口可以切换到显式 FTPS。FTP、FTPS 和 S3 可在连接前启用加密队列和重启续传。普通 FTP 会明文传输凭据和文件。建议使用 SFTP 或 FTPS。

在「偏好设置 → 同步 → 导入」选择 NestTerm 地址簿、Termora 本地导出 JSON（支持加密文件）或标准六列 CSV。可信的 Termora 文件可勾选保存 SSH 密码到系统凭据库。重新导入可补齐已有主机缺失的密码，不覆盖已保存的凭据。导出文件解锁密码与服务器登录密码用途不同。首次连接仍需核对主机指纹。导入私钥需同时从 Termora 导出主机和密钥。登录脚本不会迁移。

WebDAV 请填写独立文件地址，或在目录地址末尾加上 `/`，自动使用 `NestTerm.bin`。填写用户名和应用密码，点击「同步」即可创建或合并，冲突和删除需确认。所有设备使用相同应用密码。建议使用 HTTPS，安全覆盖要求服务器支持强 ETag 和条件写入。请勿与 Termora 共用云端文件。「导出」只保存地址簿，不包含密码。

- **手动**为默认策略。选择「数据变动时」并成功同步一次后，本次运行内的连续修改会在停止编辑 2.5 秒后合并同步。不会定时轮询，需要立即拉取其他设备的变化时点击「同步」。重启后重新输入应用密码激活。
- **范围**包括我的主机、我的密钥、关键词高亮、宏、键盘和代码片段。默认只选主机与高亮。键盘同步自定义快捷键，代码片段包含命令分组。宏与命令可能包含敏感输入，勾选前请检查。接收时不会自动执行。
- **包含 SSH 密码**是我的主机下的可选项，仅同步已保存的直连 SSH / SFTP 登录密码。密码保存在系统凭据库，通过独立加密文件 `NestTerm.bin.passwords` 同步。WebDAV 应用密码也用于解密，请只使用可信的 HTTPS 服务。首次连接仍需核对指纹。
- **我的密钥**通过 HTTPS 同步由 NestTerm 密钥管理器生成、由用户口令保护的 OpenSSH 私钥，默认文件名为 `NestTerm.bin.keys`。不同设备只补齐缺少的密钥，同名不同内容时停止，不覆盖或自动删除。私钥口令、外部路径引用、使用设备专属口令的导入密钥不上传。新设备可在密钥管理器中选择密钥关联主机。
- 密码冲突时，请选择保留本机或云端版本并再次同步。清除本机凭据、删除主机或取消勾选不会删除云端密码。要清除整个云端密码库，请先停用各设备的密码同步，再单独删除对应的 `.passwords` 文件。



## 构建与测试

准备 Node.js 24、Rust 稳定版以及对应系统的 Tauri 2 编译依赖。Windows 推荐 MSVC x64、WebView2、Perl 和 NASM。macOS 需要 Xcode 命令行工具。具体依赖与打包命令见 [GitHub Actions](.github/workflows/package.yml)。

```sh
npm ci
npm run build
npx vitest run
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

- macOS 通用开发构建可运行 `npm run tauri build -- --bundles app,dmg`。固定身份的本地签名渠道使用独立签名资料，见 [签名说明](docs/v17-coverage.md)。请勿提交任何个人签名资料。
- Windows 发布构建运行 `npm run tauri build -- --bundles nsis`。工作流使用一次性 Windows 运行器验证安装和启动，不会自动发布 Release。
- macOS 完整回归还需要 Python 3、Paramiko、pyftpdlib 和 pyOpenSSL。先执行 `cargo fetch --manifest-path src-tauri/Cargo.toml`，再运行 `npm test`、`python3 tests/storage.py --tls` 和 `python3 tests/webkit.py`。测试使用临时主机与独立数据，认证测试会创建并清理随机测试凭据。

## 发布说明

目前是候选测试版。本机打包的 macOS 版本使用本地自签名，未公证。Windows 交叉编译包未签名。请先在目标系统验证。第三方组件声明见 [THIRD-PARTY.txt](src-tauri/THIRD-PARTY.txt)。公开版内置渐变背景，可自行选择本机图片或 MP4。项目代码许可见 [LICENSE](LICENSE)。

## 致谢

感谢以下项目为 NestTerm 的设计提供灵感。

- [Termora](https://github.com/TermoraDev/termora) 的起始页、主机树和终端操作体验
- [MobaXterm](https://mobaxterm.mobatek.net/) 的服务器监控和文件管理布局
- [Termius](https://termius.com/) 的视觉设计与交互细节

NestTerm 独立开发，与上述项目没有官方关联。MIT 许可适用于本项目原创代码。第三方组件及素材保留各自的许可，详见[第三方声明](src-tauri/THIRD-PARTY.txt)。
