from os import PathLike

def run_shell(
    command: str,
    printf: bool = True,
    *,
    cwd: str | PathLike[str] | None = None,
    timeout: float | None = None,
    encoding: str = "utf-8",
) -> str: ...

def run_shell_list(
    command_list: list[str],
    printf: bool = True,
    *,
    cwd: str | PathLike[str] | None = None,
    timeout: float | None = None,
    encoding: str = "utf-8",
) -> str: ...

__all__ = ["run_shell", "run_shell_list"]
