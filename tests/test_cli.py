"""funshell 独立 Rust CLI 二进制测试。"""

import json
import os
import socket
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
BIN_NAME = "funshell.exe" if sys.platform == "win32" else "funshell"


def _find_cli_bin() -> Path | None:
    candidates: list[Path] = []
    if env_target := os.environ.get("CARGO_TARGET_DIR"):
        candidates.append(Path(env_target) / "release" / BIN_NAME)
    candidates.append(ROOT / "target" / "release" / BIN_NAME)
    try:
        meta = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps"],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        target_dir = json.loads(meta.stdout).get("target_directory")
        if target_dir:
            candidates.append(Path(target_dir) / "release" / BIN_NAME)
    except (OSError, subprocess.SubprocessError, json.JSONDecodeError):
        pass
    for path in candidates:
        if path.exists():
            return path
    return None


def _require_cli() -> Path:
    path = _find_cli_bin()
    if path is None:
        pytest.skip("CLI binary not built")
    return path


def _run_cli(bin_path: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(bin_path), *args],
        check=False,
        capture_output=True,
        text=True,
    )


def test_cli_version_and_help():
    bin_path = _require_cli()
    res = _run_cli(bin_path, "--version")
    assert res.returncode == 0
    assert "funshell 2.0.0" in res.stdout

    help_res = _run_cli(bin_path, "--help")
    assert help_res.returncode == 0
    assert "port" in help_res.stdout
    assert "name" in help_res.stdout
    assert "run" in help_res.stdout


def test_cli_port_query_real_listener():
    bin_path = _require_cli()
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as srv:
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        port = srv.getsockname()[1]

        res = _run_cli(bin_path, "port", str(port))
        assert res.returncode == 0
        assert f"pid={os.getpid()}" in res.stdout
        assert f"port={port}" in res.stdout


def test_cli_port_query_no_match():
    bin_path = _require_cli()
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as srv:
        srv.bind(("127.0.0.1", 0))
        free_port = srv.getsockname()[1]

    res = _run_cli(bin_path, "port", str(free_port))
    assert res.returncode == 0
    assert "no matching process found" in res.stdout


def test_cli_name_query_and_kill_real_child():
    bin_path = _require_cli()
    marker = f"funshell_cli_kill_{os.getpid()}"
    child = subprocess.Popen(
        [sys.executable, "-c", f"import time; _ = {marker!r}; time.sleep(30)"]
    )
    try:
        res = _run_cli(bin_path, "name", marker, "--kill", "--sig", "TERM")
        assert res.returncode == 0
        assert f"pid={child.pid}" in res.stdout
    finally:
        child.wait(timeout=5)


def test_cli_invalid_signal_rejected():
    bin_path = _require_cli()
    res = _run_cli(bin_path, "port", "8080", "--kill", "--sig", "9; id")
    assert res.returncode != 0
    assert "invalid signal" in res.stderr


def test_cli_run_subcommand():
    bin_path = _require_cli()
    res = _run_cli(bin_path, "run", "echo funshell-ok", "--capture")
    assert res.returncode == 0
    assert res.stdout.strip() == "funshell-ok"
