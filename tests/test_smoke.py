"""funshell Python 扩展（Rust PyO3）公共 API 测试。

所有测试使用无害命令、本进程临时监听端口与自建短生命周期子进程，不触碰宿主进程。
"""

import os
import socket
import subprocess
import sys
import tempfile

import pytest


def test_import_top_level():
    import funshell

    assert hasattr(funshell, "run_shell")
    assert hasattr(funshell, "run_shell_list")
    assert hasattr(funshell, "kill_process")
    assert set(funshell.__all__) == {"run_shell", "run_shell_list", "kill_process"}


def test_import_submodules():
    from funshell import kill, run

    assert hasattr(run, "run_shell")
    assert hasattr(run, "run_shell_list")
    assert hasattr(kill, "ProcInfo")
    assert hasattr(kill, "ProcessFinder")
    assert hasattr(kill, "kill_process")


def test_run_shell_printf_true_returns_exit_code_string():
    from funshell import run_shell

    assert run_shell("echo hello", printf=True) == "0"


def test_run_shell_printf_false_captures_output():
    from funshell import run_shell

    assert run_shell("echo hello world", printf=False) == "hello world"


def test_run_shell_nonzero_exit_code():
    from funshell import run_shell

    assert run_shell("exit 3", printf=True) == "3"


def test_run_shell_cwd():
    from funshell import run_shell

    with tempfile.TemporaryDirectory() as tmp:
        out = run_shell("pwd", printf=False, cwd=tmp)
        assert os.path.realpath(out) == os.path.realpath(tmp)


def test_run_shell_timeout_is_handled():
    from funshell import run_shell

    result = run_shell("sleep 5", printf=True, timeout=0.1)
    assert result == "run shell error: command timed out"

    result_cap = run_shell("sleep 5", printf=False, timeout=0.1)
    assert result_cap == "run shell error: command timed out"


def test_run_shell_list_joins_commands_with_and():
    from funshell import run_shell_list

    assert run_shell_list(["echo a", "echo b"], printf=False) == "a\nb"
    assert run_shell_list(["echo a", "echo b"], printf=True) == "0"


def test_proc_info_str_and_attrs():
    from funshell.kill import ProcInfo

    info = ProcInfo(pid=123, name="python", cmd="python3 -m foo", port=8080)
    assert info.pid == 123
    assert info.name == "python"
    assert info.cmd == "python3 -m foo"
    assert info.port == 8080
    text = str(info)
    assert "pid=123" in text
    assert "port=8080" in text


def test_process_finder_find_by_name_no_patterns_is_noop():
    from funshell.kill import ProcessFinder

    finder = ProcessFinder()
    result = finder.find_by_name(None)
    assert result is finder
    assert len(finder) == 0
    assert not finder


def test_process_finder_find_by_port_real_listener():
    from funshell.kill import ProcessFinder

    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as srv:
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        port = srv.getsockname()[1]

        finder = ProcessFinder()
        result = finder.find_by_port(port)

        assert result is finder
        assert len(finder) >= 1
        assert any(p.pid == os.getpid() and p.port == port for p in finder)
        assert list(iter(finder)) == finder.procs


def test_process_finder_find_by_name_and_kill_real_child():
    from funshell.kill import ProcessFinder

    marker = f"funshell_test_marker_{os.getpid()}"
    child = subprocess.Popen(
        [sys.executable, "-c", f"import time; _ = {marker!r}; time.sleep(30)"]
    )
    try:
        finder = ProcessFinder().find_by_name((marker,))
        assert any(p.pid == child.pid for p in finder)
        outcomes = finder.kill(pids=[child.pid], sig="TERM")
        assert outcomes == [(child.pid, True)]
    finally:
        child.wait(timeout=5)


def test_kill_process_with_no_args_is_noop():
    from funshell import kill_process

    assert kill_process() == []


def test_kill_process_end_to_end_real_child():
    from funshell import kill_process

    marker = f"funshell_kill_e2e_{os.getpid()}"
    child = subprocess.Popen(
        [sys.executable, "-c", f"import time; _ = {marker!r}; time.sleep(30)"]
    )
    try:
        outcomes = kill_process(name=(marker,), sig="TERM")
        assert (child.pid, True) in outcomes
    finally:
        child.wait(timeout=5)


def test_invalid_signal_raises_value_error():
    from funshell.kill import ProcessFinder, kill_process

    with pytest.raises(ValueError, match="invalid signal"):
        ProcessFinder().kill(pids=[999999], sig="9; id")

    with pytest.raises(ValueError, match="invalid signal"):
        kill_process(name="nonexistent", sig="INVALID_SIG")
