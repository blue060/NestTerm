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

WebDAV 默认使用应用密码加密快照。不同设备需使用同一应用密码。建议使用 HTTPS。旧快照可展开兼容选项填写独立口令。仅同步地址簿和高亮规则，不包含系统凭据。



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

### 不购买签名证书的安装方式

签名和公证不是编译必需项，只是帮助系统识别发布者。免费发布时可以直接使用本地自签名的 macOS 包和未签名的 Windows 安装器，但要告诉用户首次打开的操作：

- macOS 使用本地自签名，未经 Apple 公证。请先核实来源和校验值，遇到系统安全警告且无法确认来源时请停止安装。
- Windows：SmartScreen 会提示未知发布者。请先确认来源可信，安装和升级前核对 GitHub Release 中的 SHA256。未签名安装器的哈希文件是主要的完整性校验手段。
- 发布页应提供源码压缩包、安装包和 SHA256SUMS.txt，并说明安装包由 GitHub Actions 或本机构建生成。请勿把签名资料、系统凭据或本地壁纸原件提交进仓库。

## 致谢

感谢以下项目为 NestTerm 的设计提供灵感。

- [Termora](https://github.com/TermoraDev/termora) 的起始页、主机树和终端操作体验
- [MobaXterm](https://mobaxterm.mobatek.net/) 的服务器监控和文件管理布局
- [Termius](https://termius.com/) 的视觉设计与交互细节

NestTerm 独立开发，与上述项目没有官方关联。MIT 许可适用于本项目原创代码。第三方组件及素材保留各自的许可，详见[第三方声明](src-tauri/THIRD-PARTY.txt)。
