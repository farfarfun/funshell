//! 信号解析与校验。

use crate::error::{FunShellError, Result};

/// 将用户输入的信号名称或数字字符串规范化为标准信号编号。
///
/// 支持 `"9"`、`"15"`、`"KILL"`、`"SIGKILL"`、`"TERM"`、`"SIGTERM"` 等形式
/// （大小写不敏感，可带 `SIG` 前缀）。非法的信号名、越界编号或注入内容都会返回
/// [`FunShellError::InvalidSignal`]。
pub fn normalize_signal(sig: &str) -> Result<i32> {
    let trimmed = sig.trim();
    if trimmed.is_empty() {
        return Err(FunShellError::InvalidSignal(sig.to_string()));
    }
    let upper = trimmed.to_ascii_uppercase();
    let value = upper.strip_prefix("SIG").unwrap_or(&upper);

    if value.is_empty() {
        return Err(FunShellError::InvalidSignal(sig.to_string()));
    }

    if value.chars().all(|c| c.is_ascii_digit()) {
        let num: i32 = value
            .parse()
            .map_err(|_| FunShellError::InvalidSignal(sig.to_string()))?;
        if is_valid_signal_number(num) {
            return Ok(num);
        }
        return Err(FunShellError::InvalidSignal(sig.to_string()));
    }

    signal_from_name(value).ok_or_else(|| FunShellError::InvalidSignal(sig.to_string()))
}

#[cfg(unix)]
fn is_valid_signal_number(num: i32) -> bool {
    #[cfg(target_os = "linux")]
    const MAX_SIG: i32 = 64;
    #[cfg(not(target_os = "linux"))]
    const MAX_SIG: i32 = 31;
    (1..=MAX_SIG).contains(&num)
}

#[cfg(not(unix))]
fn is_valid_signal_number(num: i32) -> bool {
    (1..=31).contains(&num)
}

#[cfg(unix)]
fn signal_from_name(name: &str) -> Option<i32> {
    match name {
        "HUP" => Some(libc::SIGHUP),
        "INT" => Some(libc::SIGINT),
        "QUIT" => Some(libc::SIGQUIT),
        "ILL" => Some(libc::SIGILL),
        "TRAP" => Some(libc::SIGTRAP),
        "ABRT" | "IOT" => Some(libc::SIGABRT),
        "BUS" => Some(libc::SIGBUS),
        "FPE" => Some(libc::SIGFPE),
        "KILL" => Some(libc::SIGKILL),
        "USR1" => Some(libc::SIGUSR1),
        "SEGV" => Some(libc::SIGSEGV),
        "USR2" => Some(libc::SIGUSR2),
        "PIPE" => Some(libc::SIGPIPE),
        "ALRM" => Some(libc::SIGALRM),
        "TERM" => Some(libc::SIGTERM),
        "CHLD" | "CLD" => Some(libc::SIGCHLD),
        "CONT" => Some(libc::SIGCONT),
        "STOP" => Some(libc::SIGSTOP),
        "TSTP" => Some(libc::SIGTSTP),
        "TTIN" => Some(libc::SIGTTIN),
        "TTOU" => Some(libc::SIGTTOU),
        "URG" => Some(libc::SIGURG),
        "XCPU" => Some(libc::SIGXCPU),
        "XFSZ" => Some(libc::SIGXFSZ),
        "VTALRM" => Some(libc::SIGVTALRM),
        "PROF" => Some(libc::SIGPROF),
        "WINCH" => Some(libc::SIGWINCH),
        "IO" => Some(libc::SIGIO),
        "SYS" => Some(libc::SIGSYS),
        _ => None,
    }
}

#[cfg(not(unix))]
fn signal_from_name(name: &str) -> Option<i32> {
    match name {
        "HUP" => Some(1),
        "INT" => Some(2),
        "QUIT" => Some(3),
        "ILL" => Some(4),
        "TRAP" => Some(5),
        "ABRT" | "IOT" => Some(6),
        "FPE" => Some(8),
        "KILL" => Some(9),
        "SEGV" => Some(11),
        "PIPE" => Some(13),
        "ALRM" => Some(14),
        "TERM" => Some(15),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_signals_normalize() {
        assert_eq!(normalize_signal("9").unwrap(), 9);
        assert_eq!(normalize_signal("KILL").unwrap(), 9);
        assert_eq!(normalize_signal("SIGKILL").unwrap(), 9);
        assert_eq!(normalize_signal(" term ").unwrap(), 15);
        assert_eq!(normalize_signal("sigterm").unwrap(), 15);
        assert_eq!(normalize_signal("INT").unwrap(), 2);
    }

    #[test]
    fn invalid_signals_rejected() {
        for bad in ["", "  ", "0", "-1", "999", "9; id", "SIG", "NOPE"] {
            assert!(normalize_signal(bad).is_err(), "expected err for {bad:?}");
        }
    }
}
