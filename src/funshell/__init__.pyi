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

def kill_process(
    port: int | None = None,
    name: str | tuple[str, ...] | list[str] | None = None,
    *,
    sig: str = "9",
) -> list[tuple[int, bool]]: ...

__all__ = ["kill_process", "run_shell", "run_shell_list"]
