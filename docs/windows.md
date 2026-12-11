# Windows 开发与构建

支持 Windows x64。NSIS 安装包按当前用户安装，内嵌 WebView2 bootstrapper；缺少 WebView2 时需要联网下载。

## 环境

- Rust stable，工具链 `x86_64-pc-windows-msvc`。
- Visual Studio C++ Build Tools 和 Windows SDK。
- Node.js 22、`package.json` 指定的 pnpm。
- PowerShell 5.1 或 7；运行 `pnpm test:scripts` 需要 PowerShell 7（`pwsh`）。
- 构建或测试 CV 时需要 Python 和 Poetry，CI 使用 Python 3.12。

Windows 脚本位于 `scripts/windows/`，不依赖 WSL 或 Git Bash。以下命令从仓库根目录执行。

## 开发与构建

```powershell
pnpm install --frozen-lockfile
pnpm tauri dev
```

生成本地未签名安装包：

```powershell
./scripts/windows/build-windows.ps1 -Unsigned
# 同时测试并构建 CV runtime 和内部 code 验证 ZIP（code 随 App 内置）
./scripts/windows/build-windows.ps1 -BuildCv -Unsigned
```

构建入口运行脚本测试、Rust 测试和前端检查。安装包输出到 `src-tauri/target/release/bundle/nsis/`，runtime ZIP 输出到 `sidecar/cv-runtime/dist/`，内部 code ZIP 输出到 `sidecar/cv-code/dist/`。

单独构建 CV：

```powershell
./scripts/windows/build-cv.ps1
./scripts/windows/build-cv.ps1 -Mode code
./scripts/windows/build-cv.ps1 -Mode runtime
# 使用已有依赖的 Python 环境
./scripts/windows/build-cv.ps1 -Python C:/Python312/python.exe
```

CV 使用原生 Windows Python 和`sidecar/cv-runtime/build_runtime.py` 打包，runtime 平台必须匹配构建主机。测试与协议见 [mash-cv](../sidecar/cv-code/README.md)。

## ADB 与安装

Windows ADB 及两份 DLL 位于 `src-tauri/resources/adb/`。需要重新获取时运行：

```powershell
./scripts/windows/prepare-windows-adb.ps1
```

脚本从固定版本的官方 ZIP 恢复文件并校验 SHA-256。NSIS 覆盖文件前会按完整路径停止安装目录内的 ADB，释放 DLL；无法停止时中止安装，不影响其他目录的 ADB。

## MuMu 应用保活与画面采集

开启应用保活后，MuMu 为游戏分配独立显示屏，默认显示屏 0 可能只有桌面。设备仅有默认逻辑显示屏 0 时，Mash 直接使用该显示屏，跳过游戏包名、进程和 MuMu SDK 检查，不因未检测到 FGO 而阻止运行。

存在多个逻辑显示屏时，Mash 通过 MuMuManager 和设备启动 ID 匹配实例，再使用模拟器自带的 `external_renderer_ipc.dll` 查询游戏显示屏。游戏包名按 `fgo`、`fatego`、`fategrandorder` 子串匹配（不区分大小写），并确认对应应用正在运行，兼容渠道服；实际完整包名用于 SDK 查询，不根据包名判断或校验所选区服。只有一个匹配应用运行时允许后台保活；多个匹配应用运行时排除 ANR 历史快照，优先选择当前前台游戏。无法确定前台或查询前台失败时，记录警告日志，选择按包名排序的首个运行中目标游戏继续运行。

视频流、截图和输入使用同一逻辑显示屏。多显示屏 MuMu 设备上，自动化或调试无法找到目标游戏时会报错；设备选择页仍可预览桌面。每次启动任务重新查询显示屏，游戏重启后需重新启动任务。暂不支持 MuMu 应用分身。

右下角“选择设备”用于指定 ADB 连接；其下方的“选择模拟器”用于指定 MuMu 安装目录。首次使用会自动从运行进程和 Windows 安装记录发现目录。自动识别失败时可手动添加安装根目录，或在已发现的路径间切换。路径选择全局保存；启动时仍会核对所选 ADB 设备与该目录中运行实例的启动 ID。日志提示实例无法匹配时，先核对 ADB 设备，再核对安装路径。非 MuMu 设备可选“其他模拟器”；若检测到 MuMu 显示屏，会要求确认，仅可为下一次启动跳过检查。

需要配套 CV 代码支持；旧版无法确认非零显示屏时会提示更新。显示屏编号由设备动态返回，不应固定为某个值，也不能与 SurfaceFlinger 的物理显示屏编号混用。

### 分辨率排查

Mash 按首张解码画面的实际像素尺寸校验视频流。日志中的 `[scrcpy] connected to` 显示握手尺寸，`[scrcpy] first frame decoded` 显示解码尺寸。ADB 点击按设备输入尺寸换算，scrcpy 触控按视频尺寸换算。例如设备为 1600×900 时，编码后的视频可能为 1600×896。

低于 1080p 时仅支持 1280×720、1600×896、1600×900 和 1600×904 四种解码尺寸。1366×768、1536×864 等中间尺寸不受支持。长边至少 1920 且短边至少 1080 的视频流保持原有支持范围。

如果提示视频流尺寸不足或不受支持，请先将设备设为 1280×720、1600×900 或 1920×1080 后重试。若解码尺寸仍与设置不符，可按以下步骤排查。

1. 重启 MuMu 实例和游戏，再重新启动 Mash 任务。
2. 临时关闭应用保活并重启，对比游戏独立显示屏的行为。
3. 反馈时附上完整报错、stream 日志、Mash / MuMu 版本和保活开关状态。

## 发布

命令用法、凭据和多平台发布顺序见[发布指南](distribution.md)。Windows 默认 updater channel 为 `windows-stable`，可用 `-Channel` 覆盖。正式 updater 必须设置 Tauri 签名私钥，`-Unsigned` 生成的包仅供手动安装。

另一平台先发布后，检出相同应用 tag 再补发 Windows；该 tag 的清单必须包含可用的 Windows CV 组件。不同平台串行发布，以保留同版本 updater 的已有平台条目。

## CI

| Workflow | 平台 | 检查 |
| --- | --- | --- |
| [Frontend](../.github/workflows/frontend.yml) | Ubuntu | ESLint、TypeScript、Vitest、Vite |
| [Rust](../.github/workflows/rust.yml) | Windows、macOS | Rust 与脚本测试 |
| [CV](../.github/workflows/cv.yml) | Windows、macOS | pytest；涉及打包输入时验证 ZIP 与冻结运行时 |

普通检查不发布安装包。需要 NSIS 产物时，手动运行 Rust workflow 并勾选 `build_installer`，从 Actions 下载构建结果。
