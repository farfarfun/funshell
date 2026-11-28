"""进程查询与终止接口再导出（保持 ``from funshell.kill import ...`` 兼容）。"""

from ._funshell import ProcessFinder, ProcInfo, kill_process

__all__ = ["ProcInfo", "ProcessFinder", "kill_process"]
