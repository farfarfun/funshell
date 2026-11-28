//! funshell 独立原生命令行入口。

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use funshell_core::{normalize_signal, run_shell, ProcessFinder, RunOptions};

#[derive(Debug, Parser)]
#[command(
    name = "funshell",
    version,
    about = "查询端口/进程名占用情况并可选终止，以及跨平台执行 shell 命令"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// 按端口号查询占用进程
    Port {
        /// 端口号
        port: u16,
        /// 查询后直接杀掉匹配进程
        #[arg(long)]
        kill: bool,
        /// 终止信号，默认 9 (KILL)
        #[arg(long, default_value = "9")]
        sig: String,
    },
    /// 按进程名（或命令行关键字）查询进程
    Name {
        /// 进程名关键字，可传多个
        #[arg(required = true)]
        pattern: Vec<String>,
        /// 查询后直接杀掉匹配进程
        #[arg(long)]
        kill: bool,
        /// 终止信号，默认 9 (KILL)
        #[arg(long, default_value = "9")]
        sig: String,
    },
    /// 执行一条 shell 命令
    Run {
        /// 要执行的 shell 命令字符串
        command: String,
        /// 指定工作目录
        #[arg(long)]
        cwd: Option<PathBuf>,
        /// 超时时间（秒）
        #[arg(long)]
        timeout: Option<f64>,
        /// 捕获 stdout 并在结束后打印（默认实时输出到终端）
        #[arg(long)]
        capture: bool,
        /// 捕获输出时使用的字符编码
        #[arg(long, default_value = "utf-8")]
        encoding: String,
    },
}

fn print_procs(finder: &ProcessFinder) {
    if finder.is_empty() {
        println!("no matching process found");
        return;
    }
    for proc_ in &finder.procs {
        println!("{proc_}");
    }
}

fn kill_or_fail(finder: &ProcessFinder, sig: &str) -> ExitCode {
    if let Err(err) = normalize_signal(sig) {
        eprintln!("error: {err}");
        return ExitCode::from(2);
    }
    match finder.kill(None, None, sig) {
        Ok(outcomes) => {
            let failed: Vec<String> = outcomes
                .into_iter()
                .filter(|(_, ok)| !ok)
                .map(|(pid, _)| pid.to_string())
                .collect();
            if !failed.is_empty() {
                eprintln!(
                    "failed to kill PID(s) {}: kill command failed",
                    failed.join(", ")
                );
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Port { port, kill, sig } => {
            if kill {
                if let Err(err) = normalize_signal(&sig) {
                    eprintln!("error: {err}");
                    return ExitCode::from(2);
                }
            }
            let mut finder = ProcessFinder::new();
            finder.find_by_port(port);
            print_procs(&finder);
            if kill && !finder.is_empty() {
                return kill_or_fail(&finder, &sig);
            }
            ExitCode::SUCCESS
        }
        Commands::Name { pattern, kill, sig } => {
            if kill {
                if let Err(err) = normalize_signal(&sig) {
                    eprintln!("error: {err}");
                    return ExitCode::from(2);
                }
            }
            let mut finder = ProcessFinder::new();
            finder.find_by_name(Some(&pattern));
            // 命令行按关键字匹配时排除当前 funshell 进程自身，避免 `--kill` 误杀自己。
            let self_pid = std::process::id();
            finder.procs.retain(|p| p.pid != self_pid);
            print_procs(&finder);
            if kill && !finder.is_empty() {
                return kill_or_fail(&finder, &sig);
            }
            ExitCode::SUCCESS
        }
        Commands::Run {
            command,
            cwd,
            timeout,
            capture,
            encoding,
        } => {
            let opts = RunOptions {
                printf: !capture,
                cwd: cwd.as_deref(),
                timeout,
                encoding: &encoding,
            };
            let output = run_shell(&command, &opts);
            if capture {
                if !output.is_empty() {
                    println!("{output}");
                }
                if output.starts_with("run shell error:") {
                    return ExitCode::from(1);
                }
                ExitCode::SUCCESS
            } else if output == "0" {
                ExitCode::SUCCESS
            } else if let Ok(code) = output.parse::<i32>() {
                ExitCode::from((code.unsigned_abs() & 0xff).max(1) as u8)
            } else {
                eprintln!("{output}");
                ExitCode::from(1)
            }
        }
    }
}
