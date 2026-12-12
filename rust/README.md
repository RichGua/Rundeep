# RunDeep / Rust Windows 预览版 0.1

**可独立运行的原生桌面入口，适合只读分析代码。不是对旧版的覆盖升级。** 首屏不依赖 Electron、WebView、Node、模型或网络。官方运行时不内置；提交任务才启动当前选择的一个 CLI。DeepSeek Harness 是默认引擎，Codex、Claude Code 各自执行，不是由 DSH 代管的插件。没有重写三个官方引擎内部，也未移植旧插件体系。

## 先试启动，不用登录

1. Win10 22H2 / 11 x64，解压 Win64 包到新目录，双击 `rundeep.exe`。不要替换原软件。测试构建未经数字签名；如系统拦截，可检查源码后在本机编译，不要关闭系统防护。
2. 不需要模型或账号即可测速。打开解压目录的 PowerShell，运行以下命令。测速会依次打开和关闭 25 次窗口，未完成请勿操作它们。`smoke` 会额外在隔离的测试窗口里点三种模式，使用本地假引擎，**不会向模型发请求**。

```powershell
.\probe.exe .\rundeep.exe 25
.\probe.exe .\rundeep.exe smoke
```

测速从创建进程前开始，到主窗口和子控件完成同步首次重绘，输入框可见、启用且能写入并读回文本为止。每次独立进程，输出首轮、P50、P95；20 次以上才判定 P95，目标 ≤1,000 ms。**不等于 25 次重启后的冷启动**，受文件缓存、系统负载、安全扫描影响。单次首开可在系统重启后单独测 `.\probe.exe .\rundeep.exe 1`，积累至少 20 次独立冷样本再算冷启动 P95。这里不测模型首字时间。

## 使用真实引擎

只需准备你要用的官方 CLI。先确认其在普通终端独立可用，且你具备合法的服务访问和授权。程序不安装依赖、不替你登录、不保管密钥。**发送会让该引擎读取项目内容、可能将内容发往其服务并消耗额度。** 只选可信目录，检查项目级配置、插件、MCP、hook、环境与供应商策略；只读请求不是对全部文件读取和第三方插件的隔离保证。

- **DeepSeek Harness**（默认）：对照 [官方 CLI](https://github.com/deepseek-ai/deepseek-harness/blob/bb6cdc38265d7e445b9ae6e18ff025cc918a9b87/docs/cli-help.md) 及 [headless 源码](https://github.com/deepseek-ai/deepseek-harness/tree/bb6cdc38265d7e445b9ae6e18ff025cc918a9b87/packages/bundle/headless)。另静态核对了 [npm 0.2.2-rc.5](https://www.npmjs.com/package/@deepseek-ai/dsh/v/0.2.2-rc.5) 的 bin 路径、配套 headless 的参数和 final 事件。该 npm 版本标注 Node ≥24.9.0；较新源码的要求更高。用 `dsh headless --help` 确认 `--permission-mode`、`--approval-policy` 和 `--json`。官方 headless 默认忽略 GUI 已保存的登录，按启动环境、项目 `.env`、`$DSH_HOME/.env` 查找 API 配置，勿把密钥贴进任务或提交到仓库。成功后可勾选“继续上次 DSH 会话”；仅在同一规范化目录、未切换模式、当前窗口内有效。默认每次新建。DSH 自身可能持久化会话。
- **Codex**：使用 [官方非交互模式](https://developers.openai.com/codex/noninteractive/)，需要支持 `codex exec --json --ephemeral --sandbox read-only -`。推荐已信任的 Git 工作目录；不跳过信任检查。每次新建任务，不转移 DSH 或 Claude 历史。
- **Claude Code**：使用 [官方 CLI](https://code.claude.com/docs/en/cli-reference)，需要支持 `-p`、`--output-format json`、`--restricted`、`--permission-mode dontAsk` 和 `--no-session-persistence`。仅开放 Read / Glob / Grep 内置工具，限制 MCP，不接入非官方源码。若版本、认证或地区不可用，直接失败，不换引擎。

默认只从绝对 PATH 条目寻找原生 `dsh.exe`、`codex.exe`、`claude.exe`，及 npm 标准目录中的 DSH / Codex JS 入口。JS 由 `node.exe` 直接执行，不运行 `.cmd`、`.bat`、`.ps1`。若仅有自定义包装器，可先在启动应用的 PowerShell 里指定官方程序绝对路径（下面只设本次终端，按需选用并核实真实路径）：

```powershell
$env:RUNDEEP_NODE = 'C:\Program Files\nodejs\node.exe'
$env:RUNDEEP_DSH = "$env:APPDATA\npm\node_modules\@deepseek-ai\dsh\lib\bin.js"
$env:RUNDEEP_CODEX = "$env:APPDATA\npm\node_modules\@openai\codex\bin\codex.js"
$env:RUNDEEP_CLAUDE = "$env:USERPROFILE\.local\bin\claude.exe"
.\rundeep.exe
```

先选引擎和项目，在下方编辑框输入任务，点击“发送任务”或 Ctrl + Enter。示例：**指出项目启动到首次绘制之间必须等待的步骤，给出源文件和依据，不修改任何文件。** 任务运行中禁止切换引擎。可停止本地进程，无法撤销服务端已产生的费用。异常时保留输入；请单独在官方终端核对 CLI 版本和认证，不要分享密钥或含隐私的原始日志。

## 工程边界

- [旧架构](https://github.com/RichGua/Rundeep/blob/c25f7b6409aac1a2472ce722121f464c5d071acb/docs/architecture.md) 在创建 BrowserWindow 前准备 Profile、Cordis 和 Web 服务。[旧 pin](https://github.com/RichGua/Rundeep/blob/c25f7b6409aac1a2472ce722121f464c5d071acb/upstream.json) 是 b150a55 / 0.1.1-rc.2，并非本版 headless 兼容性承诺。新实现与旧版并存，不迁移历史记录、插件、模型和账号配置。
- `src/desktop.rs`：原生 Win32 Unicode 控件，先显示首屏；用户选目录后才调用系统选择器，提交后才在后台查 CLI、验证目录和启动进程。无预热服务器。
- `src/lib.rs`、`src/transport.rs`、`src/job.rs`：参数固定，提示词走 UTF-8 stdin，Windows 子进程先挂起，绑定独占 Job Object 后再恢复；停止、超时或主进程退出时终止关联进程。任务限时 10 分钟，主进程不记录原始 stderr。引擎继承启动环境及自己的配置，不是独立容器。
- `src/events.rs`：接收 DSH、Codex 流事件及 Claude JSON，仅显示阶段和最终答案。要求子进程退出码为 0；DSH 同时校验会话一致和 final.reason.kind=completed，Codex 要有 turn.completed，Claude 必须成功且非错误。工具完成不是任务成功。单行最多 4 MiB，总响应最多 32 MiB。
- 还没有原生逐项审批、写代码权限、逐 token 渲染、跨引擎记忆、插件市场或旧版 SDK 功能等价性。DSH 官方 Windows 沙箱文档将 ACL 限制列为 [部分执行](https://github.com/deepseek-ai/deepseek-harness/blob/bb6cdc38265d7e445b9ae6e18ff025cc918a9b87/packages/sandbox/sandbox-local/README.md)。后续应先接 DSH SDK stdio 与 Codex app-server 审批，再开启受控编辑。

## 从源码编译

在 Windows 安装 Rust stable（已使用 1.90.0）及 MSVC C++ 工具链。源码目录执行：

```powershell
cargo fmt --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked --bin rundeep --example probe
.\target\release\examples\probe.exe .\target\release\rundeep.exe 25
.\target\release\examples\probe.exe .\target\release\rundeep.exe smoke
```

**已验证**：Linux 离线 9 个单元测试和 1 组真实子进程集成测试（仅自制假 CLI）；Linux、Windows GNU/MSVC 目标 Clippy；Windows x64 GNU release 交叉编译。**未验证**：真实 Windows 桌面交互、冷启动成绩、真实 CLI 已授权调用、网络和模型响应。无在线推理、无正式发布。
