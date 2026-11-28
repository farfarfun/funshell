# 更新日志

## [2.0.0] - 2026-11-28

### 变更

- 核心完全切换为 Rust 三 crate 工作区（`funshell-core` + `funshell` 独立原生 CLI + `funshell-py` PyO3 扩展），对齐 `funget` / `funsecret` 架构。
- Python 包（`pip install funshell`）要求 Python >= 3.12，零运行时依赖（移除 `farlog`、`typer` 依赖），不再在 wheel 中安装 `funshell` 命令；CLI 统一通过 `apt` / `brew` / `cargo install` / GitHub Releases 静态二进制分发。
- 跨平台进程与端口发现改为原生实现（`sysinfo` + Linux `/proc/net` + 原生信号系统调用），不再强依赖 `ps` / `lsof` / `ss` / `kill` 外部命令。
- 保持原有 Python 公共 API 完整兼容（`funshell.run_shell`、`run_shell_list`、`kill_process`，以及 `funshell.run` / `funshell.kill` 子模块中的 `ProcInfo`、`ProcessFinder`），执行阻塞命令时释放 GIL。

### 新增

- 原生 CLI 新增 `funshell run` 子命令，支持 `--cwd`、`--timeout`、`--capture`、`--encoding`。
- 新增 `packaging/build-deb.sh` 与 GitHub Actions CI / Release 工作流，支持多平台 wheel、静态二进制、`.deb` 与 crates.io 发布。

## [1.0.23] - 2026-09-21

### 新增

- 增加可复现的 `uv.lock` 依赖锁定文件。

### 修复

- 修正 README 示例导入路径，并让进程终止 API 正确报告失败结果。

### 变更

- 使用 Python 3.10 内置泛型写法，补齐测试依赖版本下限。

### 废弃

- 无。
