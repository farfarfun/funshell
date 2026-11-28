"""funshell —— 跨平台 shell 命令执行与端口/进程查杀（Rust 核心 + PyO3 扩展）。

本模块仅做再导出，核心实现位于 Rust 扩展 ``funshell._funshell``，Python 侧零运行时依赖。
独立命令行二进制请通过 apt / brew / cargo install / GitHub Releases 安装。
"""

from ._funshell import kill_process, run_shell, run_shell_list

__all__ = ["kill_process", "run_shell", "run_shell_list"]
