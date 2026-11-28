//! funshell 纯 Rust 核心库。
//!
//! 提供 shell 命令执行、按端口/进程名发现进程与原生进程终止能力。

pub mod error;
pub mod proc;
pub mod run;
pub mod signal;

pub use error::{FunShellError, Result};
pub use proc::{
    dedup_procs, find_processes_by_name, find_processes_by_port, kill_pids, kill_process, ProcInfo,
    ProcessFinder,
};
pub use run::{run_shell, run_shell_list, RunOptions};
pub use signal::normalize_signal;
