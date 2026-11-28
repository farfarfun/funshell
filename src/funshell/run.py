"""Shell 命令执行接口再导出（保持 ``from funshell.run import ...`` 兼容）。"""

from ._funshell import run_shell, run_shell_list

__all__ = ["run_shell", "run_shell_list"]
