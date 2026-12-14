# CV 原生运行时

## 构建与加载

- 本目录维护 Python 依赖和锁文件、OCR 模型、启动器及 PyInstaller 构建逻辑。业务源码、测试数据和训练工具放在 [cv-code/](../cv-code/)。
- [build_runtime.py](build_runtime.py) 负责构建时的平台选择，不导入或打包业务代码。[启动器](runtime_launcher.py)在进程启动时通过 `MASH_CV_CODE_DIR` 加载业务代码。
- 运行时 ZIP 以 `mash-cv-runtime/` 为根目录，启动器放在根目录，OCR 模型放在其下的 `_internal/mash_cv/models/`。移动源码时保持安装路径 `app_data_dir()/runtime/mash-cv/runtime/<version>/` 不变。

## 版本与发布

- 各平台独立维护运行时版本，保持 [versions.toml](../../versions.toml) 与[运行时清单](../../src-tauri/resources/runtime-manifest.json)一致。
- 应用发布 CI 校验清单，在各平台锁定版本的已发布运行时上验证应用内置代码。不得仅因运行时源码变更或移动阻断发布，也不根据 Git 历史判断二进制兼容性。本地发布脚本保留对原生构建输入的 Git 路径检查。
- 业务代码 ZIP 按应用版本命名，仅供内部兼容性测试。禁止单独发布业务代码、创建独立版本或标签。

## 测试与打包

在本目录运行以下命令。普通测试无需设备或打包产物。Windows 打包产物的冒烟测试需要本地构建的运行时和候选代码包。

| 用途 | 命令 |
| --- | --- |
| 安装锁定的依赖 | `poetry install --no-root` |
| 运行识别业务和原生运行时测试 | `poetry run pytest` |
| 构建目标平台的原生运行时 | `poetry run python build_runtime.py` |
| 构建内部候选代码包 | `poetry run python ../cv-code/build_code.py` |
