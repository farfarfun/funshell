//! Shell 命令执行实现。

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::Duration;

use encoding_rs::Encoding;
use wait_timeout::ChildExt;

/// Shell 命令执行选项。
#[derive(Debug, Clone)]
pub struct RunOptions<'a> {
    /// `true` 时实时继承终端输出并返回退出码字符串；`false` 时捕获 stdout 并返回去首尾空白的字符串。
    pub printf: bool,
    /// 可选工作目录。
    pub cwd: Option<&'a Path>,
    /// 可选超时时间（秒）。
    pub timeout: Option<f64>,
    /// 捕获输出时使用的字符编码名称，默认 `"utf-8"`。
    pub encoding: &'a str,
}

impl Default for RunOptions<'_> {
    fn default() -> Self {
        Self {
            printf: true,
            cwd: None,
            timeout: None,
            encoding: "utf-8",
        }
    }
}

fn build_shell_command(command: &str, cwd: Option<&Path>) -> Command {
    #[cfg(unix)]
    let mut cmd = {
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(command);
        c
    };

    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(command);
        c
    };

    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd
}

fn exit_status_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return -sig;
        }
    }
    -1
}

fn wait_with_optional_timeout(
    child: &mut Child,
    timeout: Option<f64>,
) -> std::io::Result<Option<ExitStatus>> {
    match timeout {
        None => child.wait().map(Some),
        Some(secs) => {
            let dur = if secs.is_nan() || secs <= 0.0 {
                Duration::ZERO
            } else {
                Duration::from_secs_f64(secs)
            };
            match child.wait_timeout(dur)? {
                Some(status) => Ok(Some(status)),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    Ok(None)
                }
            }
        }
    }
}

fn decode_bytes(bytes: &[u8], encoding: &str) -> Result<String, String> {
    let label = encoding.trim().to_ascii_lowercase();
    if label == "utf-8" || label == "utf8" || label == "utf_8" {
        return std::str::from_utf8(bytes)
            .map(|s| s.to_string())
            .map_err(|e| format!("utf-8 decode error: {e}"));
    }

    let enc = Encoding::for_label(label.as_bytes())
        .ok_or_else(|| format!("unknown encoding: {encoding}"))?;
    let (cow, _, had_errors) = enc.decode(bytes);
    if had_errors {
        return Err(format!("{encoding} decode error: invalid byte sequence"));
    }
    Ok(cow.into_owned())
}

/// 执行单条 shell 命令。
///
/// 与既有 Python 契约保持一致：
/// - `opts.printf == true`：实时输出到终端，返回退出码字符串（如 `"0"`、`"3"`）。
/// - `opts.printf == false`：捕获 stdout，按 `opts.encoding` 解码并去掉首尾空白后返回。
/// - 超时返回 `"run shell error: command timed out"`；IO 或编码错误返回 `"run shell error: ..."`。
pub fn run_shell(command: &str, opts: &RunOptions<'_>) -> String {
    let mut cmd = build_shell_command(command, opts.cwd);

    if opts.printf {
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return format!("run shell error: {e}"),
        };
        match wait_with_optional_timeout(&mut child, opts.timeout) {
            Ok(Some(status)) => exit_status_code(status).to_string(),
            Ok(None) => "run shell error: command timed out".to_string(),
            Err(e) => format!("run shell error: {e}"),
        }
    } else {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return format!("run shell error: {e}"),
        };

        // 在后台线程持续排空 stdout 和 stderr，避免输出超过管道缓冲时阻塞超时等待。
        let stdout_handle = child.stdout.take().map(|mut pipe| {
            thread::spawn(move || {
                let mut buf = Vec::new();
                let res = pipe.read_to_end(&mut buf);
                res.map(|_| buf)
            })
        });
        let stderr_handle = child.stderr.take().map(|mut pipe| {
            thread::spawn(move || {
                let mut sink = Vec::new();
                let _ = pipe.read_to_end(&mut sink);
            })
        });

        let wait_res = wait_with_optional_timeout(&mut child, opts.timeout);
        let stdout_bytes = stdout_handle
            .map(|h| match h.join() {
                Ok(Ok(bytes)) => Ok(bytes),
                Ok(Err(e)) => Err(e.to_string()),
                Err(_) => Err("stdout reader thread panicked".to_string()),
            })
            .unwrap_or_else(|| Ok(Vec::new()));
        if let Some(h) = stderr_handle {
            let _ = h.join();
        }

        match wait_res {
            Ok(Some(_status)) => match stdout_bytes {
                Ok(bytes) => match decode_bytes(&bytes, opts.encoding) {
                    Ok(text) => text.trim().to_string(),
                    Err(e) => format!("run shell error: {e}"),
                },
                Err(e) => format!("run shell error: {e}"),
            },
            Ok(None) => "run shell error: command timed out".to_string(),
            Err(e) => format!("run shell error: {e}"),
        }
    }
}

/// 批量执行多条 shell 命令，使用 `&&` 连接（前一条失败则终止后续执行）。
pub fn run_shell_list<S: AsRef<str>>(commands: &[S], opts: &RunOptions<'_>) -> String {
    let joined: Vec<&str> = commands.iter().map(AsRef::as_ref).collect();
    let command = joined.join(" && ");
    run_shell(&command, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printf_true_returns_exit_code() {
        let out = run_shell("echo hello", &RunOptions::default());
        assert_eq!(out, "0");

        let out = run_shell("exit 3", &RunOptions::default());
        assert_eq!(out, "3");
    }

    #[test]
    fn printf_false_captures_and_trims() {
        let opts = RunOptions {
            printf: false,
            ..Default::default()
        };
        assert_eq!(run_shell("echo hello world", &opts), "hello world");
    }

    #[test]
    fn run_shell_list_joins_with_and() {
        let opts = RunOptions {
            printf: false,
            ..Default::default()
        };
        assert_eq!(run_shell_list(&["echo a", "echo b"], &opts), "a\nb");
        assert_eq!(
            run_shell_list(&["echo a", "echo b"], &RunOptions::default()),
            "0"
        );
    }

    #[test]
    fn timeout_kills_child_and_returns_message() {
        let opts = RunOptions {
            printf: true,
            timeout: Some(0.1),
            ..Default::default()
        };
        assert_eq!(
            run_shell("sleep 5", &opts),
            "run shell error: command timed out"
        );

        let cap_opts = RunOptions {
            printf: false,
            timeout: Some(0.1),
            ..Default::default()
        };
        assert_eq!(
            run_shell("sleep 5", &cap_opts),
            "run shell error: command timed out"
        );
    }

    #[test]
    fn cwd_works_and_invalid_cwd_reports_error() {
        let opts = RunOptions {
            printf: false,
            cwd: Some(Path::new("/tmp")),
            ..Default::default()
        };
        let out = run_shell("pwd", &opts);
        assert!(out.ends_with("/tmp") || out.contains("tmp"));

        let bad_opts = RunOptions {
            printf: false,
            cwd: Some(Path::new("/definitely/nonexistent/funshell_dir_xyz")),
            ..Default::default()
        };
        let err = run_shell("echo hi", &bad_opts);
        assert!(err.starts_with("run shell error:"));
    }
}
