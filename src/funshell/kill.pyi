from collections.abc import Iterable, Iterator

class ProcInfo:
    pid: int
    name: str
    cmd: str
    port: int | None

    def __init__(
        self,
        pid: int,
        name: str,
        cmd: str,
        port: int | None = None,
    ) -> None: ...
    def __eq__(self, other: object) -> bool: ...

class ProcessFinder:
    procs: list[ProcInfo]

    def __init__(self) -> None: ...
    def find_by_name(
        self,
        patterns: str | Iterable[str] | None = None,
    ) -> ProcessFinder: ...
    def find_by_port(self, port: int) -> ProcessFinder: ...
    def kill(
        self,
        *,
        procs: list[ProcInfo] | None = None,
        pids: list[int] | None = None,
        sig: str = "9",
    ) -> list[tuple[int, bool]]: ...
    def __len__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __iter__(self) -> Iterator[ProcInfo]: ...

def kill_process(
    port: int | None = None,
    name: str | tuple[str, ...] | list[str] | None = None,
    *,
    sig: str = "9",
) -> list[tuple[int, bool]]: ...

__all__ = ["ProcInfo", "ProcessFinder", "kill_process"]
