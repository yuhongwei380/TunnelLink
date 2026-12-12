# 构建与发布

本文面向构建和维护人员。客户端安装与连接方法见[使用说明](../README.md)，日常开发见[开发指南](development.md)。

Windows 安装包在 Windows 本机构建；macOS 应用与 DMG 在 Mac 上构建，并分别验证 Apple Silicon 和 Intel 目标。当前发布目标为 Windows x64 和 macOS，不提供 Linux 安装包。

## 企业打包方式

- **本地打包**。按[本地打包预配](routing.md#本地打包预配)准备 OVPN 和可选策略，设置[加密主密钥](#内置配置加密)，在源码根目录运行 `node build.mjs --edition employee` 或 `node build.mjs --edition developer`。本地构建不读取 GitHub Secrets。
- **私有仓库已有完整源码**。直接使用[手动发版工作流](#github-actions-手动发版)，在私有仓库配置对应版本的 Secrets。
- **公开源码与企业打包分仓**。按以下步骤配置私有仓库。公开仓库保留无内置配置版，企业主密钥、配置与安装包只在私有环境处理。

### 双仓打包

当前仓库的 [manual-release.yml](../.github/workflows/manual-release.yml) 默认检出工作流所在仓库。以下是私有仓库 `TunnelLink-Enterprise` 的接入示例，需要在该仓库单独配置。

1. 在公开仓库选择已审核且包含加密模块的提交。确认该提交包含 `make/config-crypto.mjs`、`make/lib/config-crypto.mjs` 和 `ui/src-tauri/src/config_crypto.rs`。记录完整的 40 位提交 SHA。
2. 把同一提交的工作流复制到私有仓库的 `.github/workflows/manual-release.yml`。用下面的步骤替换原来的 `actions/checkout` 步骤，填入实际 SHA，保留其他步骤。这样公开源码会直接检出到工作目录根层，后续命令仍在源码根目录运行。此例不会读取私有仓库中的其他文件。

```yaml
- name: 检出已审核的 Tunnel Link 源码
  uses: actions/checkout@v6
  with:
    repository: yuhongwei380/TunnelLink
    ref: '替换为已审核的完整提交SHA'
    persist-credentials: false
    fetch-tags: false
```

3. 将工作流合入私有仓库默认分支。根据下方[版本表](#github-actions-手动发版)在私有仓库添加 Secrets，限制工作流修改和执行权限。构建脚本能读取敏感输入，更新源码前请重新审核提交并修改 `ref`。
4. 在私有仓库进入 **Actions → 手动发版 → Run workflow**。例如要构建研发版，选择 `developer` 和 `windows`、`macos` 或 `both`。私有仓库无需勾选 `public_profiles`。界面中的分支选择决定使用哪份企业工作流，公开源码版本由上面的 `ref` 决定。
5. 在这次运行的 **Artifacts** 下载产物，解压后核对安装包与同目录 `build-info.json` 中的 `artifacts[].sha256`。Windows 可用 `Get-FileHash -Algorithm SHA256 -LiteralPath "安装包路径"`，macOS 可用 `shasum -a 256 "安装包路径"`。选择 `all` 时按子目录区分三个同名安装包。

**调试文件留存**。当前工作流仅上传安装包和校验清单，不上传 `builtin.enc` 或 `builtin.keys`。如果需要用管理员工具排查某次发版，企业工作流需在打包成功后、构建机释放前，将当次的 `.cache/work/<平台>/<版本>/source/resources/settings/builtin.enc` 单独归档到受限存储，并记录源码 SHA、平台、版本、主密钥版本和运行编号。不要归档 `builtin.keys` 或整个工作目录。重新构建会生成新密文，预检文件不能代替最终构建的密文。详见[管理员离线排查](#内置配置加密)。

## GitHub Actions 手动发版

将 [manual-release.yml](../.github/workflows/manual-release.yml) 和对应源码合入默认分支后，在 **Actions → 手动发版 → Run workflow** 选择分支、平台和发版版本。平台可选 `windows`（默认）、`macos` 或 `both`（同时构建两个平台）。Windows 包面向 Windows 10/11 x64，使用 GitHub 托管的 `windows-2022` 构建机。macOS 包使用 `macos-26` 构建机，架构为 Apple Silicon（arm64）。

默认选择 `import-only`，无需配置 Secrets，用户安装后自行导入 `.ovpn`。工作流仅手动触发，不检查或创建 Tag 和 GitHub Release，版本号沿用所选分支的项目版本。

| 发版版本              | 内容                      | 必需的 Actions Secrets                                  |
| --------------------- | ------------------------- | ------------------------------------------------------- |
| `import-only`（默认） | 无内置配置                | 无                                                      |
| `employee`            | 普通员工版                | `CONFIG_ENCRYPTION_KEY`、`ENTERPRISE_OVPN`              |
| `demo`                | Demo 客户版               | `CONFIG_ENCRYPTION_KEY`、`DEMO_OVPN`                    |
| `developer`           | 研发人员版                | `CONFIG_ENCRYPTION_KEY`、`ENTERPRISE_OVPN`、`DEMO_OVPN` |
| `all`                 | 员工、Demo 和研发三个版本 | `CONFIG_ENCRYPTION_KEY`、`ENTERPRISE_OVPN`、`DEMO_OVPN` |

在执行工作流的仓库中打开 **Settings → Secrets and variables → Actions → New repository secret**，按版本分别添加以下内容。无需将原文提交到 Git。

| Secret                    | 内容                                                                                                                                      |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `CONFIG_ENCRYPTION_KEY`   | 在可信本机运行 `node make/config-crypto.mjs keygen` 生成的 64 位十六进制字符串，备份到企业密钥管理器。详见[内置配置加密](#内置配置加密)。 |
| `ENTERPRISE_OVPN`         | 企业 `client.ovpn` 多行原文，证书等材料内嵌。                                                                                             |
| `DEMO_OVPN`               | Demo `client.ovpn` 多行原文，研发版要求与企业配置不同。                                                                                   |
| `ENTERPRISE_ROUTING_JSON` | 可选，企业 [routing-policy.json](routing.md#本地打包预配) 的 JSON 原文。                                                                  |
| `DEMO_ROUTING_JSON`       | 可选，仅研发版的 Demo 配置读取。独立 Demo 版始终使用原始连接设置。                                                                        |

**内置配置经过加密，但持有程序的人仍可能逆向恢复原文。** 公开仓库仅在勾选 `public_profiles` 后允许构建内置版。只在所选配置和策略均可公开下载时勾选。含私有配置的构建应使用访问受限的私有仓库。

成功后在本次运行的 **Artifacts** 下载各平台的安装包和包含 SHA-256 的 `build-info.json`，保留 7 天。

## 内置配置加密

普通员工、Demo、研发和自定义内置版均需要环境变量 `CONFIG_ENCRYPTION_KEY`，包括使用 `--prepare-only` 的预检。密钥为 32 个随机字节，用 64 个十六进制字符表示。缺失或格式错误时构建失败。无内置配置版不需要密钥，也不会生成密文或嵌入派生密钥。用户通过客户端导入的 OVPN 继续使用原有本地存储格式。

在受信任的构建机上操作。以下示例仅用于一次性测试，生成的主密钥只在当前终端会话中设置。正式构建请从密钥管理器注入并妥善备份主密钥。不要将密钥写入命令参数、日志、项目文件或 Git。GitHub Actions 使用同名 Secret，仅内置版需要设置。单独执行 `keygen` 会向标准输出打印密钥，不要在 CI 中执行。

```powershell
# Windows PowerShell
$env:CONFIG_ENCRYPTION_KEY = node make/config-crypto.mjs keygen
node build.mjs --edition employee --prepare-only
node make/config-crypto.mjs verify .cache/work/windows/employee/source/resources/settings/builtin.enc
node build.mjs --edition employee
Remove-Item Env:CONFIG_ENCRYPTION_KEY
```

```sh
# macOS
export CONFIG_ENCRYPTION_KEY="$(node make/config-crypto.mjs keygen)"
node build.mjs --edition employee --prepare-only
node make/config-crypto.mjs verify .cache/work/macos/employee/source/resources/settings/builtin.enc
node build.mjs --edition employee
unset CONFIG_ENCRYPTION_KEY
```

每次构建生成新盐，并通过 HKDF-SHA256 为主配置、预置策略和可选 Demo 配置分别派生密钥。使用 AES-256-GCM 独立加密，每段使用随机 12 字节 nonce，并认证格式版本、分段名称、数量和盐。Rust 在读取配置时解密并校验，失败时拒绝加载。统一打包还检查编译后的主程序包含本次密文，且不含完整原始配置、序列化策略或主密钥文本。

**管理员离线排查**。保留与目标构建对应的 `builtin.enc`，下次构建会覆盖它。自定义非发行版的路径为 `.cache/work/<平台>/source/resources/settings/builtin.enc`。在已设置原主密钥的环境下，`verify` 只报告通过校验的分段名。确需原文时，在访问受限的目录运行以下命令，将输入、输出路径替换为实际路径。输出是含敏感信息的明文 JSON，不会覆盖已有文件。不要提交、上传或转发该文件。

```sh
node make/config-crypto.mjs decrypt /private/builtin.enc /private/debug.json
```

**保护范围**。主密钥不编译进客户端。为支持免激活自动连接，程序仍包含该构建的派生密钥。不要向未授权人员分发程序或构建缓存，尤其不要上传隔离目录中的 `builtin.keys`。此设计减少直接检索配置明文的风险，不能阻止本机调试、逆向或恶意替换整个程序。原始输入文件、运行时策略副本及原生引擎所需的临时配置仍需通过目录权限保护。加密不替代每人独立凭据和服务端授权。

## 本地打包预配

需要预设企业域名、网段或 DNS 时，请按[本地打包预配](routing.md#本地打包预配)准备 `custom-config/profiles/` 下的文件，再执行带 `--edition` 的命令。可先用 `node build.mjs --edition employee --prepare-only` 检查员工版的策略。下文不带 `--edition` 的单配置命令不读取这些策略。

## 统一入口

仓库根目录的 `node build.mjs` 是面向私有配置的统一构建入口。它自动识别当前操作系统，把当前工作树复制到隔离的 `.cache/work/<平台>/source`，在编译前将内置配置加密到隔离目录的 `resources/settings/builtin.enc`，然后调用本页后面的 Windows 或 macOS 原生打包脚本。安装包与 `build-info.json`（记录源码版本、配置哈希和安装包哈希）只保存在 `build_dist/<平台>/` 下，重复构建直接覆盖同名安装包；校验通过后，构建缓存 `.cache/work/<平台>/source/.cache/packaging/` 中的安装包副本会被删除，磁盘上不会留下第二份安装包。

所有命令均在仓库根目录执行。先将完整、内嵌证书的连接配置放入 `custom-config/client.ovpn`，按需修改 `custom-config/app-branding.json`，再执行：

```sh
node build.mjs
```

统一入口也可通过 `npm run package:unified` 调用；`npm run setup:unified` 等同于 `node build.mjs --prepare-only`。`npm run build` 只生成前端静态文件，不执行安装包构建。

`custom-config/app-branding.json` 存在时，会覆盖隔离源码中的 `resources/settings/app-branding.json`；不存在时使用仓库默认品牌配置。连接配置可通过 `node build.mjs --profile PATH` 指定其他文件。配置要求与 Git 忽略规则见[自定义构建配置](../custom-config/README.md)。

发布本仓库的新打包逻辑后，直接从包含该提交的工作树执行统一入口即可；`.git`、`custom-config/`、旧私有目录、仓库根目录的 Node.js 依赖与旧安装包不会复制进去。隔离源码按内容增量同步，删除已移除的源码文件，同时保留其中的 `.cache/`、`node_modules/` 和 Tauri 生成目录链接；未变化的源码和品牌覆盖保留修改时间，内置密文与派生密钥每次重新生成，供编译器增量构建。

构建前自动检查 `.cache/work/<平台>/build.lock`：锁所属进程已经退出时，删除中断构建遗留的锁并继续，无需手动清理；仍在运行的构建会保留锁，防止同时修改同一份缓存。空白或损坏的锁会在超过 30 秒后自动清理，避免误删刚创建、尚未写完的锁。

构建默认优先检查本地缓存：

- 原生引擎的版本、固定提交、架构、构建配置及哈希匹配时直接复用；Windows 同时检查 TAP 类型和 OpenSSL DLL。
- 需要编译引擎时，优先使用 `.cache/work/<平台>/openvpn3-*` 下已检出的固定提交和 CMake 产物，源码命中时不访问上游。首次缺失才拉取锁定提交；失败后保留源码和编译缓存供重试。
- Node.js 依赖首次由锁文件安装并记录缓存标记，后续检查清单、锁文件、Node.js 版本、系统架构及已安装依赖记录；匹配时跳过 `npm ci`，不匹配时使用 `npm ci --prefer-offline`。
- Rust 的 `.cache/cargo-target/`、npm 下载缓存和驱动缓存均跨次构建保留。这里只清理交付后的安装包副本，不清理编译缓存。

`node build.mjs --force-engine` 会复用本地源码并执行引擎的干净重编译；`--skip-engine` 要求已有引擎通过校验。直接调用 Windows 引擎脚本时可传 `-Force`；macOS 可设置 `FORCE_OPENVPN3_BUILD=1`。如需完全重新下载源码，可先将对应 `openvpn3-*` 缓存目录移走。Windows 的 `-KeepWorkDir` 和 macOS 的 `OPENVPN3_KEEP_WORKDIR` 兼容保留，工作目录现在默认保留。

统一入口要求 Node.js 22+，Windows 构建要求 x64 Node.js 和 Windows 主机，macOS 构建要求 Intel 或 Apple Silicon Mac。首次构建可自动准备缺少的工具；使用 `--no-auto-install-deps` 跳过自动安装。`--prepare-only` 只复制当前源码并替换私有配置，不安装依赖、不编译。运行 `node build.mjs --help` 查看全部参数。

## 内置配置地址脱敏

统一构建前，修改 `custom-config/log-privacy.json`：

```json
{
  "builtinProfile": {
    "enabled": true
  }
}
```

`true` 开启，`false` 关闭，不要加引号。然后执行 `node build.mjs`，该设置会随编译写入客户端。开启后隐藏内置配置在客户端日志、复制、导出及错误提示中的服务器域名、端口和解析后的公网 IP，配置列表不返回内置服务器的域名及公网候选地址，内网 IP 保留；导入配置不受影响。`custom-config/` 示例和仓库默认配置均为关闭，需要时按上面的示例开启。

直接运行平台打包或 Tauri 构建命令时，修改 `resources/settings/log-privacy.json`。修改配置后需要重新构建安装包。完整说明及脱敏范围见[自定义构建配置](../custom-config/README.md#内置配置地址脱敏)。

## 构建链与输出

平台专用脚本分别保存在 `make/windows/` 和 `make/macos/`；`make/` 根目录只保留通用脚本。

| 入口或目录                                                  | 用途                                                        |
| ----------------------------------------------------------- | ----------------------------------------------------------- |
| `make/windows/`                                             | Windows 引擎编译、驱动准备、NSIS 安装钩子、安装包构建与验证 |
| `make/macos/`                                               | macOS 引擎编译、应用/DMG 构建与运行库验证                   |
| `build.mjs`、`make/build.mjs`、`make/lib/`                  | 统一构建入口、依赖准备、隔离源码快照、配置替换与产物归集    |
| `custom-config/`                                            | 统一构建使用的本地连接配置与品牌覆盖                        |
| `resources/settings/`                                       | 默认连接配置、品牌、文案和依赖版本锁                        |
| `ui/src-tauri/`                                             | Rust 原生后端、Cargo 锁文件、桌面图标和 Tauri 平台配置      |
| `make/tests/`                                               | 构建与打包测试、前端逻辑测试及共享夹具                      |
| `make/tauri.mjs`                                            | 选择 Rust 工具链、同步元数据并启动 Tauri CLI                |
| `make/collect-tauri.mjs`                                    | 归集当前版本安装包并生成哈希记录                            |
| `make/sync-branding.mjs`、`make/prepare-agreement.mjs`      | 同步应用名称和版本，生成安装器协议 RTF                      |
| `make/openvpn3-release.mjs`、`make/record-engine-build.mjs` | 版本、源码提交、引擎哈希与许可记录                          |
| `make/prepare-tauri.mjs`                                    | 调用对应平台的资源校验和签名逻辑                            |
| `make/verify-desktop-stack.mjs`                             | 检查 Tauri 依赖、配置与旧运行时遗留                         |

这些 Node.js 脚本只在构建机运行，安装包不携带 Node.js 或 Electron 运行时。

`make/tauri.mjs` 从 `ui/` 启动 Tauri CLI，原生配置文件位于 `ui/src-tauri/tauri*.conf.json`；前端构建钩子和资源路径已按此目录布局配置。使用仓库根目录的 npm 命令执行开发、编译和打包。

下面的平台专用脚本直接使用当前工作树中的 `resources/settings/`，不应用 `custom-config/` 的配置覆盖。需要带自定义配置的隔离构建时，使用上述 `node build.mjs` 入口。

最终安装包统一放在 `build_dist/<平台>/`；前端静态文件位于 `.cache/frontend/`。统一入口的中间安装包位于隔离源码的 `.cache/packaging/`。Tauri 原始产物位于 `.cache/cargo-target/` 下对应目标的 `bundle/` 目录。

## Windows

### 环境

需要 Node.js、Rust stable MSVC、Visual Studio C++ Build Tools 和 Windows SDK。编译 OpenVPN 引擎还需要 Git、CMake、OpenSSL 开发库，以及 Asio 和 fmt 头文件。

引擎脚本会检测依赖，默认尝试安装缺少的工具或下载头文件。希望手动管理环境时，使用打包入口的 `-NoAutoInstallDeps` 选项，并提前准备依赖。OpenSSL、Asio 和 fmt 的自定义位置可通过当前 PowerShell 环境指定：

```powershell
$env:OPENSSL_ROOT_DIR = 'C:\Program Files\OpenSSL-Win64'
$env:ASIO_INCLUDE_DIR = 'D:\dependencies\asio\include'
$env:FMT_INCLUDE_DIR = 'D:\dependencies\fmt\include'
```

`ASIO_INCLUDE_DIR` 下需要有 `asio.hpp`，`FMT_INCLUDE_DIR` 下需要有 `fmt/core.h`。脚本自动下载的头文件位于被忽略的 `.cache/deps/`，不需要沿用旧文档中的本机项目路径或全局 vcpkg 配置。

### 构建

入口为 `make/windows/package.ps1`，原生引擎编译脚本为同目录的 `build-openvpn3.ps1`。

一键入口使用锁文件安装前端依赖，并按需构建或复用已验证的 x64 `tap0901` 引擎：

```powershell
npm run package:win
```

可选参数：

```powershell
npm run package:win -- -ForceOpenVpnBuild
npm run package:win -- -SkipOpenVpnBuild
npm run package:win -- -NoAutoInstallDeps
```

`-SkipOpenVpnBuild` 仅复用版本、提交和哈希都匹配的引擎；缺少引擎、运行库或构建记录会直接失败。

需要分步执行时：

```powershell
npm ci
npm run build:openvpn3:win
npm run dist:win
```

原生引擎与 OpenSSL/MSVC DLL 放在 `.cache/native/bin/windows-x64/`。安装包命名为 `build_dist/windows/Tunnel Link-Tauri-Setup-<version>-x64.exe`，原始 NSIS 产物位于 `.cache/cargo-target/x86_64-pc-windows-msvc/release/bundle/nsis/`。

Windows 和 macOS 的卸载入口均内置在客户端“关于软件”中，需二次确认后清除当前账户的凭据及应用数据。Windows 入口调用 NSIS 正式卸载程序并保留共享 TAP 驱动/适配器；macOS 将应用移入废纸篓，DMG 无需额外搭配卸载脚本。

### 驱动与 WebView2

`resources/settings/windows-tap-driver.json` 固定 TAP-Windows6 9.27.0 的官方下载地址和 SHA-256。构建钩子下载 `dist.win10.zip`，缓存到 `.cache/tap-windows6/`，校验后将 amd64 驱动和许可文件放到 `.cache/native/drivers/windows-x64/tap-windows6/`。源码地址保存在来源记录中，源码压缩包不随安装包分发。

安装器通过 `make/windows/installer-hooks.nsh` 调用 `make/windows/install-tap-driver.ps1`，校验签名、复用健康的 `tap0901` 适配器，必要时安装或修复。安装失败会终止并记录 `driver-install.log`；卸载时保留共享驱动和适配器。当前不使用 DCO。安装包只包含 `make/windows/install-tap-driver.ps1` 这一运行时辅助脚本；同目录的编译、打包和验证工具不作为资源分发。

TAP 驱动已离线内置，WebView2 默认复用系统版本。缺少运行时时，安装器会联网下载。隔离网络部署可在 `ui/src-tauri/tauri.windows.conf.json` 中把 `webviewInstallMode.type` 改为 `offlineInstaller`，代价是安装包变大。安装器要求 WebView2 111+。

### 开发机驱动准备

`npm run tauri:dev` 不执行驱动安装。开发机可以先安装一次本项目的安装包；也可在准备驱动后，由管理员 PowerShell 执行：

```powershell
npm run prepare:driver:win
powershell -NoProfile -ExecutionPolicy Bypass -File make/windows/install-tap-driver.ps1 -DriverDirectory "$PWD/.cache/native/drivers/windows-x64/tap-windows6" -LogPath "$PWD/.cache/driver-install.log"
```

## macOS

构建机需要 Node.js、Rust stable、Git、CMake、Xcode Command Line Tools 及 OpenVPN 3 的原生开发依赖。客户端最低系统版本为 macOS 26；应用声明、Rust 编译和新编译引擎的默认部署目标统一读取 `ui/src-tauri/tauri.macos.conf.json` 的 `minimumSystemVersion`。引擎、应用和所有非系统 dylib 必须匹配当前构建架构。

入口为 `make/macos/package.sh`，同目录的 `build-openvpn3.sh` 负责引擎编译，`verify-runtime.mjs` 负责运行库校验。

默认一键构建：

```sh
node build.mjs
```

在使用原生 arm64 构建环境的 M 系列 Mac 上，默认生成可供 M 系列芯片使用的 arm64 DMG，无需额外指定目标架构、部署版本或合并双架构二进制。统一入口自动准备依赖、应用 `custom-config/` 覆盖并完成打包，产物位于 `build_dist/macos/`。

下层 `npm run package:mac` 脚本会按需执行 `npm ci`，检查引擎版本和依赖，并按需编译引擎。可通过环境变量控制复用：

```sh
FORCE_OPENVPN3_BUILD=1 npm run package:mac
SKIP_OPENVPN3_BUILD=1 npm run package:mac
```

也可分步执行：

```sh
npm ci
npm run build:openvpn3:mac
npm run dist:mac
```

引擎和动态库位于 `.cache/native/bin/macos/`。打包前校验依赖路径、架构及版本，修正链接和签名均在构建机完成；打包后再次检查运行库。`.app` 和 DMG 由 Tauri 生成，DMG 归集到 `build_dist/macos/`。终端用户不需要 Homebrew、`otool` 或 `install_name_tool`。

macOS 打包默认使用 Tauri 的 CI DMG 模式（`CI=true`、`TAURI_BUNDLER_DMG_IGNORE_CI=false`），跳过调用 Finder 的 AppleScript，避免 AppleEvent 超时或自动化权限问题。DMG 仍包含应用和指向“应用程序”的拖拽入口；窗口大小、背景及图标位置不再通过 Finder 定制。`node build.mjs`、`npm run package:mac` 和 `npm run dist:mac` 均使用此模式。

发布签名使用 `APPLE_SIGNING_IDENTITY`，公证凭据在 Mac 的 Tauri 构建环境中配置。默认 `tauri.macos.conf.json` 的 `signingIdentity` 为 `-`，给完整 `.app` 及内置引擎使用本地 ad-hoc 签名；这只能校验完整性，不代表 Apple 已认可开发者或完成公证。经浏览器、DingTalk 等渠道下载后，系统仍可能拒绝启动，甚至提示 `.app`“已损坏”。不能仅凭提示归因于构建机或目标机的系统版本。正式分发需使用 Developer ID Application 证书，设置 `APPLE_SIGNING_IDENTITY` 覆盖临时签名，并提供 Tauri 所需的公证凭据。macOS 产物需要在 Mac 上完成构建和实机验证。

归集 DMG 前会验证整个 `.app` 的严格签名、DMG 校验和，并单独记录构建机上的 Gatekeeper 评估结果到 `build-verification.json` 的 `macosVerification`。统一构建入口还会将这些结果保留到最终交付目录的 `build-info.json`。无证书的本地构建允许生成安装包，但 Gatekeeper 拒绝时会明确输出提示；构建机评估通过也不等于所有目标机器都已验证。该过程不调用 Finder。

没有开发者证书、仅测试自己构建的应用时，先将应用拖入“应用程序”，检查签名完整性：

```sh
codesign --verify --deep --strict --verbose=2 "/Applications/YueshuDemoTunnel.app"
```

将示例名称替换为自己的应用名称。只有上述检查通过、并确认是自己的可信构建后，才可移除这一个应用的下载隔离标记并启动：

```sh
xattr -dr com.apple.quarantine "/Applications/YueshuDemoTunnel.app"
open "/Applications/YueshuDemoTunnel.app"
```

这只是该应用的本机测试处理，不会把安装包变成已公证的正式发行版。如果签名检查失败，应重新获取或重新打包，不能用移除隔离标记来当作修复。需要进一步区分签名、映像完整性和 Gatekeeper 问题时，可在 Mac 上运行：

```sh
node make/macos/verify-package.mjs "/Applications/YueshuDemoTunnel.app" "/path/to/Installer.dmg"
```

该命令输出三类检查结果；签名或映像校验失败会报错，Gatekeeper 未接受则退出码为 2。跨机器测试时也应对比原始 DMG 与下载后的 `shasum -a 256`，确认传输未改变文件。

交付给用户的 DMG 采用 macOS 常见的拖拽安装方式：用户可以把应用拖入“应用程序”后启动；如果从 DMG 直接打开，客户端会检测到应用尚未安装并显示复制提示。用户确认后，应用通过 macOS 的 `ditto` 复制到 `/Applications`，打开复制后的应用并退出当前实例。用户选择稍后时仍可继续查看协议，但下次从未安装位置启动仍会再次提示。

## 验证安装包

通用检查及前端构建：

```sh
npm run check
npm run test:native
npm run build
```

Windows 驱动安装逻辑测试不安装驱动、不要求 Pester，也不提升权限：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File make/tests/install-tap-driver.Tests.ps1
```

依赖真实驱动文件和缓存归档的集成测试需先准备驱动；这些测试校验资源和打包暂存，不执行驱动安装：

```powershell
npm run prepare:driver:win
npm run test:packaging:integration
```

Windows 安装包检查入口为 `make/windows/verify-installer.ps1`，需要 7-Zip，默认路径为 `C:\Program Files\7-Zip\7z.exe`：

```powershell
npm run verify:installer:win -- -Installer "build_dist/windows/Tunnel Link-Tauri-Setup-<version>-x64.exe"
```

该检查解包并验证版本、引擎和资源哈希、驱动签名、协议及许可，确认未携带旧桌面运行时，生成 `package-verification.json`。归集脚本另生成 `build-verification.json`，记录当前安装包的时间、大小和 SHA-256。

发布前在目标系统检查首次安装、重复安装、真实网关认证、路由、DNS、断开清理、退出，以及 Windows 静默安装失败和重启提示。

## 版本与许可

[`resources/settings/openvpn3-release.json`](../resources/settings/openvpn3-release.json) 是版本的唯一来源，当前锁定的版本、发布标签和完整提交均以该文件为准。升级时先核实官方发布标签与提交，再更新该文件并运行：

```sh
npm run sync:branding
```

随后分别重建 Windows/macOS 原生引擎。版本会同步到 npm、Cargo、Tauri 和界面；旧版本、错误提交或哈希不匹配会阻止打包。引擎旁的 `ovpncli-build.json` 保存精确版本、提交和二进制哈希。

用户协议源文件是 `resources/legal/USER-AGREEMENT.txt`；构建时在 `.cache/legal/` 生成 Unicode RTF，生成文件不提交。协议修订时同时更新正文日期与 `ui/src/components/AboutDialog.tsx` 中的 `AGREEMENT_REVISION`。Windows 安装向导展示协议；macOS 在首次启动时要求接受协议。

`resources/legal/` 保存客户端用户协议；顶层 `LICENSES/` 保存各开源组件许可证原文（AGPL、MPL、OpenSSL 特别许可、TAP 驱动、字体等）与第三方来源说明；组合作品整体按 AGPL-3.0-only 分发（含上游 OpenSSL 链接附加许可；对应源码按 AGPL §6(d) 在指定发布地点提供，见顶层 NOTICE）。安装包附带许可和来源记录（安装目录 `legal/` 与 `legal/licenses/`），不附带 OpenVPN 3 或 TAP 驱动源码压缩包。

## 客户端配置功能

统一构建的功能开关放在 `custom-config/client-features.json`。`resources/settings/client-features.json` 仅作为直接 Cargo/Tauri 构建的默认值。命令行参数优先于 `custom-config` 配置，`custom-config` 配置优先于仓库默认值。JSON 中的 `_comment` 字段用于给构建者说明选项，程序会忽略这些字段。

```json
{
  "builtinProfile": {
    "enabled": true,
    "displayName": "Internal Tunnel",
    "description": ""
  },
  "profileImport": { "enabled": true }
}
```

名称和说明均在编译时确定，名称为空时使用 Internal Tunnel。Demo 版本可以填写 Demo 测试环境及隔离说明；实际网络隔离由服务端提供。

```bash
# 外部体验版，仅内置配置
node build.mjs --builtin-profile=enabled --profile-import=disabled --profile custom-config/client.ovpn

# 内部通用版，内置配置和导入配置共存
node build.mjs --builtin-profile=enabled --profile-import=enabled --profile custom-config/client.ovpn

# 纯导入版，无需私有配置文件
node build.mjs --builtin-profile=disabled --profile-import=enabled
```

两项同时关闭会失败；关闭内置配置时传入 --profile 也会失败。纯导入版清空隔离源码中的内置配置，Rust 构建不读取或嵌入该配置。关闭导入会同时禁止历史导入项的连接，不删除用户磁盘数据。构建记录包含最终能力设置。

直接 Cargo/Tauri 构建使用 resources/settings/client-features.json，Rust 构建脚本同样验证能力组合。用于代码检查且本地尚无引擎/驱动资源时，可临时设置 TAURI_CONFIG 为 {"bundle":{"resources":[]}}；该方式仅用于检查和测试，不可用于发布安装包。

导入按 OpenVPN 2.6 的配置文件语法处理注释、引号、转义、多个 `remote`、多个 `<connection>` 块和官方 inline 块；普通客户端指令交给随包 OpenVPN 3 引擎校验，不再维护一份不完整的自定义指令白名单。配置中的外部 `ca`、`cert`、`key`、`extra-certs`、`crl-verify`、`dh`、`pkcs12`、`auth-user-pass`、`http-proxy-user-pass`、`tls-auth`、`tls-crypt` 和 `tls-crypt-v2` 文件会在导入时由原生选择器明确选择并转换为 inline 材料。支持账号密码、仅证书和组合认证；`client-cert-not-required` 会转换为 OpenVPN Connect 使用的 `setenv CLIENT_CERT 0`。脚本、插件、配置包含、任意输出路径、加密私钥、硬件令牌、MFA，以及 OpenVPN Connect 明确不支持的模式仍会拒绝。导入会检查 PEM、证书与私钥匹配，并调用随包引擎 `--eval`；没有随包引擎时不能完成导入。引擎拒绝的配置不会保存。
