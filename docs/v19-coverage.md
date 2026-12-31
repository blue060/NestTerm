# 0.19.0 候选版

## NestTerm 更名与首页修订

应用名、窗口标题、图标 SVG 标题、打包名称、工作流和文档统一为 NestTerm。保留圆角终端图形、应用 ID、旧钥匙串助手路径和加密数据标识，以兼容原配置。历史截图仅作开发存档。

起始页改为 NestTerm 字符标志、常驻搜索框和多级主机树。支持添加主机、折叠和展开、搜索自动展开、点击连接及右键管理。折叠状态与侧栏独立，当前运行期间保留。隔离 WebKit 使用七台虚拟主机核对布局并更新 README 截图。重新构建前端，31 项前端测试通过。

前端生产构建通过，Vitest 31 项通过，Rust 13 项通过、9 项忽略。Tauri 通用 macOS NestTerm.app 构建通过。本次未重新生成固定签名 DMG 或 Windows 安装器，旧 release 目录不适合直接发布。

## 界面与连接

- 对照 Termora 的 WelcomePanel.kt、NewHostTree.kt，保留 NestTerm 标志与快捷入口。主机列表按最近使用、收藏及原顺序排列，首页搜索名称、分组、标签和登录地址，保留右键操作。
- 桌面图标从同一个终端符号重新绘制，使用 Tauri CLI 生成 PNG、ICNS、ICO。六个背景选项统一为 64 像素高，远山自动迁移为乡村小屋。四张 WebP 来自用户提供的图片。
- Linux 监控独立于主机栏，位于终端和状态栏之间。窄窗口按可用宽度收起次要字段。保留原采集周期与切换会话时停止采样的策略。
- 新建或编辑主机时填入密码或私钥口令，主按钮将明确显示保存凭据。先核对指纹，再验证身份后保存。只测试会清空刚输入的密码。登录时也可勾选保存，以后从首页或侧栏直接使用系统凭据。未关闭操作系统授权，未在配置中存储明文。保存凭据无法替代服务器要求的二次验证。

## 验证范围

前端 31 项通过，Rust 常规测试 13 项通过。回环 SSH、SFTP、凭据、跳板机、监控、X11、FTP、S3 与跨进程恢复测试通过。没有连接用户的服务器。macOS WebKit 在独立环境验证首页、监控位置、背景切换与同高、MP4、侧栏拖动、分屏与终端输入。压力测试见 v19-final.json。截图使用示例数据。

macOS Apple Silicon 使用本机固定身份签名，DMG 经过校验、只读挂载、深度签名验证、钥匙串组件与图标比对。签名夹具跨两个测试构建验证临时凭据读写和删除，拒绝非授权调用。尚未做 Apple Developer ID 公证或其他用户机器上的升级测试。GitHub 通用 macOS 构建不具备本机固定签名身份。

Windows x64 使用 macOS 上的 Rust、LLVM、MinGW-w64 交叉编译，NSIS 封装。检查了 x64 主程序的 PE 导入表、WebView2Loader.dll、许可声明与安装脚本。安装器本身是标准 32 位 NSIS 引导程序。没有 Windows 实机验证或 Authenticode 签名。GitHub Actions 添加了仅在 GitHub 托管 Windows 运行器执行的安装、启动与卸载检查，尚未触发。发布前请额外实测凭据重启复用、资源管理器拖放、Shift+Tab 和升级卸载。

公开发布前请确认壁纸再分发许可、项目授权方式和第三方声明。未上传 GitHub。源码压缩包按明确文件列表生成，排除编译缓存、用户配置及本机签名材料。

## 无付费签名发布

本渠道不使用 Apple Developer ID 或 Windows Authenticode。README 增加免费发布指引：macOS 使用右键打开或移除 quarantine 属性，Windows 使用 SmartScreen 例外，并要求核对 SHA256SUMS。README 明确本地自签名不是 Apple 公证，也不能作为发布者身份。

## 首次上传检查

- 仓库已初始化为 MIT 许可。发布前使用 `git status` 复核 183 个初始文件；`node_modules`、`dist`、编译缓存、`release/`、签名证书和用户配置均被忽略。
- 敏感内容扫描未发现真实服务器地址、明文凭据或私钥。测试脚本仅包含固定的 `test-only` 密码测试资料。公开前仍不要在 Issue、截图或录屏中暴露真实主机。
- 首次上传建议流程：在 GitHub 创建空仓库，不要自动生成 README 或 LICENSE；运行 `git add` 后检查状态；首次提交，例如 `git commit -m "Initial release"`；用 `git branch -M main` 和 `git remote add origin git@github.com:<owner>/<repo>.git` 连接远端；`git push -u origin main` 上传源码。
- Release 不提交二进制，建议在 GitHub 上创建 `v0.19.0` 标签，然后把已生成的 DMG、EXE、source zip 和 SHA256SUMS.txt 作为 Release 资产上传。首次运行 Actions 工作流，可在 GitHub 界面手动触发或通过标签触发，用 Windows 运行器补齐实机安装检查。
