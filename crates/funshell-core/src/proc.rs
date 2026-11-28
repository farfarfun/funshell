//! 跨平台进程查询（按名称/命令行、按监听端口）与进程终止。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::process::Command;

use log::{error, info, warn};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::error::Result;
use crate::signal::normalize_signal;

/// 进程的标识、命令和可选监听端口信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    /// 进程 ID。
    pub pid: u32,
    /// 进程名。
    pub name: String,
    /// 完整命令行。
    pub cmd: String,
    /// 可选监听端口号。
    pub port: Option<u16>,
}

impl ProcInfo {
    /// 创建一条进程信息记录。
    pub fn new(
        pid: u32,
        name: impl Into<String>,
        cmd: impl Into<String>,
        port: Option<u16>,
    ) -> Self {
        Self {
            pid,
            name: name.into(),
            cmd: cmd.into(),
            port,
        }
    }
}

impl fmt::Display for ProcInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cmd_prefix: String = self.cmd.chars().take(80).collect();
        match self.port {
            Some(p) => write!(
                f,
                "pid={} name={} port={} | {}",
                self.pid, self.name, p, cmd_prefix
            ),
            None => write!(f, "pid={} name={} | {}", self.pid, self.name, cmd_prefix),
        }
    }
}

fn load_system_processes() -> System {
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    sys
}

fn process_name_and_cmd(sys: &System, pid: u32) -> (String, String) {
    if let Some(proc_) = sys.process(Pid::from_u32(pid)) {
        let name = proc_.name().to_string_lossy().into_owned();
        let cmd_parts: Vec<String> = proc_
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let cmd = if cmd_parts.is_empty() {
            name.clone()
        } else {
            cmd_parts.join(" ")
        };
        (name, cmd)
    } else {
        (pid.to_string(), pid.to_string())
    }
}

/// 按进程名或命令行（大小写不敏感子串匹配，命中任一关键字即匹配）查找进程。
pub fn find_processes_by_name<S: AsRef<str>>(patterns: &[S]) -> Vec<ProcInfo> {
    let lowered: Vec<String> = patterns.iter().map(|p| p.as_ref().to_lowercase()).collect();
    if lowered.is_empty() {
        return Vec::new();
    }

    let sys = load_system_processes();
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for (pid, proc_) in sys.processes() {
        let pid_u32 = pid.as_u32();
        if !seen.insert(pid_u32) {
            continue;
        }
        let name = proc_.name().to_string_lossy().into_owned();
        let cmd_parts: Vec<String> = proc_
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let cmd = if cmd_parts.is_empty() {
            name.clone()
        } else {
            cmd_parts.join(" ")
        };
        let full_lower = format!("{name} {cmd}").to_lowercase();
        if lowered.iter().any(|pat| full_lower.contains(pat)) {
            results.push(ProcInfo::new(pid_u32, name, cmd, None));
        }
    }

    results.sort_by_key(|p| p.pid);
    results
}

/// 按端口号查找占用进程。
///
/// - Linux：优先直接解析 `/proc/net/{tcp,tcp6,udp,udp6}` 与 `/proc/<pid>/fd`（零外部命令依赖，
///   精简容器内同样可用），无结果时回退尝试 `lsof` / `ss`。
/// - macOS：使用内置 `lsof` 并通过 `sysinfo` 补全完整命令行。
/// - Windows：使用内置 `netstat -ano` 并通过 `sysinfo` 补全进程名与命令行。
pub fn find_processes_by_port(port: u16) -> Vec<ProcInfo> {
    let sys = load_system_processes();
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    #[cfg(target_os = "linux")]
    {
        find_port_linux_proc(port, &sys, &mut seen, &mut results);
    }

    #[cfg(unix)]
    {
        if results.is_empty() {
            find_port_lsof(port, &sys, &mut seen, &mut results);
        }
        if results.is_empty() {
            find_port_ss(port, &sys, &mut seen, &mut results);
        }
    }

    #[cfg(windows)]
    {
        find_port_windows_netstat(port, &sys, &mut seen, &mut results);
    }

    results.sort_by_key(|p| p.pid);
    results
}

#[cfg(target_os = "linux")]
fn parse_proc_net_inodes(content: &str, target_port: u16) -> HashSet<u64> {
    let mut inodes = HashSet::new();
    for line in content.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        // /proc/net/{tcp,tcp6,udp,udp6} 格式：
        // sl local_address rem_address st tx_queue:rx_queue tr:tm->when retrnsmt uid timeout inode ...
        if fields.len() < 10 {
            continue;
        }
        let local_port = fields[1]
            .rsplit_once(':')
            .and_then(|(_, hex)| u16::from_str_radix(hex, 16).ok());
        if local_port == Some(target_port) {
            if let Ok(inode) = fields[9].parse::<u64>() {
                if inode > 0 {
                    inodes.insert(inode);
                }
            }
        }
    }
    inodes
}

#[cfg(target_os = "linux")]
fn find_port_linux_proc(
    port: u16,
    sys: &System,
    seen: &mut HashSet<u32>,
    results: &mut Vec<ProcInfo>,
) {
    let mut target_inodes = HashSet::new();
    for path in [
        "/proc/net/tcp",
        "/proc/net/tcp6",
        "/proc/net/udp",
        "/proc/net/udp6",
    ] {
        if let Ok(content) = std::fs::read_to_string(path) {
            target_inodes.extend(parse_proc_net_inodes(&content, port));
        }
    }
    if target_inodes.is_empty() {
        return;
    }

    let entries = match std::fs::read_dir("/proc") {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let fname = entry.file_name();
        let pid: u32 = match fname.to_str().and_then(|s| s.parse().ok()) {
            Some(p) => p,
            None => continue,
        };
        if seen.contains(&pid) {
            continue;
        }
        let fd_dir = entry.path().join("fd");
        let fds = match std::fs::read_dir(fd_dir) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let mut matched = false;
        for fd in fds.flatten() {
            if let Ok(link) = std::fs::read_link(fd.path()) {
                if let Some(s) = link.to_str() {
                    if let Some(inner) =
                        s.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']'))
                    {
                        if let Ok(inode) = inner.parse::<u64>() {
                            if target_inodes.contains(&inode) {
                                matched = true;
                                break;
                            }
                        }
                    }
                }
            }
        }
        if matched && seen.insert(pid) {
            let (name, cmd) = process_name_and_cmd(sys, pid);
            results.push(ProcInfo::new(pid, name, cmd, Some(port)));
        }
    }
}

#[cfg(unix)]
fn find_port_lsof(port: u16, sys: &System, seen: &mut HashSet<u32>, results: &mut Vec<ProcInfo>) {
    let out = match Command::new("lsof")
        .args(["-i", &format!(":{port}"), "-P", "-n"])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return,
    };
    let text = String::from_utf8_lossy(&out);
    for line in text.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let pid: u32 = match parts[1].parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if !seen.insert(pid) {
            continue;
        }
        let (sys_name, sys_cmd) = process_name_and_cmd(sys, pid);
        let name = if sys_name == pid.to_string() {
            parts[0].to_string()
        } else {
            sys_name
        };
        let cmd = if sys_cmd == pid.to_string() && parts.len() > 8 {
            parts[8..].join(" ")
        } else {
            sys_cmd
        };
        results.push(ProcInfo::new(pid, name, cmd, Some(port)));
    }
}

#[cfg(unix)]
fn find_port_ss(port: u16, sys: &System, seen: &mut HashSet<u32>, results: &mut Vec<ProcInfo>) {
    let out = match Command::new("ss")
        .args(["-tlnp", &format!("sport = :{port}")])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return,
    };
    let text = String::from_utf8_lossy(&out);
    for line in text.lines().skip(1) {
        for pid in extract_ss_pids(line) {
            if !seen.insert(pid) {
                continue;
            }
            let (name, cmd) = process_name_and_cmd(sys, pid);
            let final_cmd = if cmd == pid.to_string() {
                line.trim().to_string()
            } else {
                cmd
            };
            results.push(ProcInfo::new(pid, name, final_cmd, Some(port)));
        }
    }
}

#[cfg(unix)]
fn extract_ss_pids(line: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    let mut rest = line;
    while let Some(idx) = rest.find("pid=") {
        rest = &rest[idx + 4..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(pid) = digits.parse::<u32>() {
            pids.push(pid);
        }
    }
    pids
}

#[cfg(windows)]
fn find_port_windows_netstat(
    port: u16,
    sys: &System,
    seen: &mut HashSet<u32>,
    results: &mut Vec<ProcInfo>,
) {
    let out = match Command::new("netstat").args(["-ano"]).output() {
        Ok(o) if o.status.success() => o.stdout,
        _ => return,
    };
    let text = String::from_utf8_lossy(&out);
    let suffix = format!(":{port}");
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let proto = parts[0].to_ascii_uppercase();
        if proto != "TCP" && proto != "UDP" {
            continue;
        }
        if !parts[1].ends_with(&suffix) {
            continue;
        }
        let pid: u32 = match parts.last().and_then(|s| s.parse().ok()) {
            Some(p) if p > 0 => p,
            _ => continue,
        };
        if !seen.insert(pid) {
            continue;
        }
        let (name, cmd) = process_name_and_cmd(sys, pid);
        results.push(ProcInfo::new(pid, name, cmd, Some(port)));
    }
}

/// 向指定 PID 列表发送信号。先校验信号合法性，再逐一发送，返回 `(pid, success)` 列表。
pub fn kill_pids(pids: &[u32], sig: &str) -> Result<Vec<(u32, bool)>> {
    let signal_num = normalize_signal(sig)?;
    let mut outcomes = Vec::with_capacity(pids.len());

    #[cfg(not(unix))]
    let sys = load_system_processes();

    for &pid in pids {
        #[cfg(unix)]
        let success = send_unix_signal(pid, signal_num);

        #[cfg(not(unix))]
        let success = {
            let _ = signal_num;
            sys.process(Pid::from_u32(pid))
                .map(|p| p.kill())
                .unwrap_or(false)
        };

        if success {
            info!("kill -{sig} {pid}");
        } else {
            error!("kill -{sig} {pid} 失败");
        }
        outcomes.push((pid, success));
    }

    Ok(outcomes)
}

#[cfg(unix)]
fn send_unix_signal(pid: u32, signal_num: i32) -> bool {
    let Ok(raw_pid) = i32::try_from(pid) else {
        return false;
    };
    if raw_pid <= 0 {
        return false;
    }
    // SAFETY: `libc::kill` 仅向指定正数 PID 发送合法信号编号，不涉及内存不安全操作。
    let rc = unsafe { libc::kill(raw_pid, signal_num) };
    rc == 0
}

/// 按进程名或端口查找进程，并可链式调用终止。
#[derive(Debug, Default, Clone)]
pub struct ProcessFinder {
    /// 最近一次查找得到的进程列表。
    pub procs: Vec<ProcInfo>,
}

impl ProcessFinder {
    /// 创建空的进程查找器。
    pub fn new() -> Self {
        Self { procs: Vec::new() }
    }

    /// 按进程名/命令行关键字查找，结果保存在 `self.procs` 中并返回 `&mut self` 便于链式调用。
    pub fn find_by_name<S: AsRef<str>>(&mut self, patterns: Option<&[S]>) -> &mut Self {
        self.procs.clear();
        let Some(pats) = patterns else {
            return self;
        };
        self.procs = find_processes_by_name(pats);
        if !self.procs.is_empty() {
            info!("find_by_name -> {} process(es)", self.procs.len());
        }
        self
    }

    /// 按监听端口查找，结果保存在 `self.procs` 中并返回 `&mut self` 便于链式调用。
    pub fn find_by_port(&mut self, port: u16) -> &mut Self {
        self.procs = find_processes_by_port(port);
        if !self.procs.is_empty() {
            info!(
                "find_by_port port={port} -> {} process(es)",
                self.procs.len()
            );
        } else {
            warn!(
                "find_by_port port={port} -> no process found. \
                 If the port is in use, the process may belong to another user (try sudo) \
                 or run inside a container."
            );
        }
        self
    }

    /// 终止进程。不传 `procs`/`pids` 时默认使用 `self.procs`。
    pub fn kill(
        &self,
        procs: Option<&[ProcInfo]>,
        pids: Option<&[u32]>,
        sig: &str,
    ) -> Result<Vec<(u32, bool)>> {
        let pid_list: Vec<u32> = if let Some(explicit_pids) = pids {
            explicit_pids.to_vec()
        } else if let Some(explicit_procs) = procs {
            explicit_procs.iter().map(|p| p.pid).collect()
        } else {
            self.procs.iter().map(|p| p.pid).collect()
        };
        kill_pids(&pid_list, sig)
    }

    /// 查到的进程数量。
    pub fn len(&self) -> usize {
        self.procs.len()
    }

    /// 是否未查到任何进程。
    pub fn is_empty(&self) -> bool {
        self.procs.is_empty()
    }
}

/// 一步到位：按端口号和/或进程名查找并终止进程。
///
/// `port` 与 `names` 都为 `None` 时不做任何操作并返回空列表。
pub fn kill_process<S: AsRef<str>>(
    port: Option<u16>,
    names: Option<&[S]>,
    sig: &str,
) -> Result<Vec<(u32, bool)>> {
    if port.is_none() && names.is_none() {
        return Ok(Vec::new());
    }

    // 先校验信号，避免找不到进程时漏报非法信号或找到后才报错。
    let _ = normalize_signal(sig)?;

    let mut pids = BTreeSet::new();
    let mut finder = ProcessFinder::new();

    if let Some(p) = port {
        finder.find_by_port(p);
        for proc_ in &finder.procs {
            pids.insert(proc_.pid);
        }
    }
    if let Some(pats) = names {
        finder.find_by_name(Some(pats));
        for proc_ in &finder.procs {
            pids.insert(proc_.pid);
        }
    }

    if pids.is_empty() {
        info!("kill_process: no processes matched");
        return Ok(Vec::new());
    }

    let pid_vec: Vec<u32> = pids.into_iter().collect();
    let outcomes = kill_pids(&pid_vec, sig)?;
    let ok_count = outcomes.iter().filter(|(_, ok)| *ok).count();
    info!("kill_process -> killed {ok_count}/{}", outcomes.len());
    Ok(outcomes)
}

/// 辅助函数：将一组 `ProcInfo` 按 PID 去重保持稳定顺序。
pub fn dedup_procs(procs: Vec<ProcInfo>) -> Vec<ProcInfo> {
    let mut map: HashMap<u32, ProcInfo> = HashMap::new();
    let mut order = Vec::new();
    for p in procs {
        if let std::collections::hash_map::Entry::Vacant(e) = map.entry(p.pid) {
            order.push(p.pid);
            e.insert(p);
        }
    }
    order
        .into_iter()
        .filter_map(|pid| map.remove(&pid))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn proc_info_display_formats_port_and_truncates_cmd() {
        let info = ProcInfo::new(123, "python", "python3 -m foo", Some(8080));
        let text = info.to_string();
        assert_eq!(text, "pid=123 name=python port=8080 | python3 -m foo");

        let long_cmd = "a".repeat(120);
        let no_port = ProcInfo::new(42, "demo", long_cmd, None);
        let s = no_port.to_string();
        assert!(s.starts_with("pid=42 name=demo | "));
        assert_eq!(s.split(" | ").nth(1).unwrap().chars().count(), 80);
    }

    #[test]
    fn finder_none_patterns_is_noop() {
        let mut finder = ProcessFinder::new();
        finder.find_by_name::<&str>(None);
        assert!(finder.is_empty());
    }

    #[test]
    fn kill_process_no_args_is_noop() {
        let out = kill_process::<&str>(None, None, "9").unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn find_by_port_discovers_local_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let my_pid = std::process::id();

        let procs = find_processes_by_port(port);
        assert!(
            procs
                .iter()
                .any(|p| p.pid == my_pid && p.port == Some(port)),
            "expected current test pid {my_pid} on port {port}, got {procs:?}"
        );
        drop(listener);
    }

    #[test]
    fn spawn_and_kill_real_child_process() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 30"])
            .spawn()
            .unwrap();
        let pid = child.id();

        let outcomes = kill_pids(&[pid], "TERM").unwrap();
        assert_eq!(outcomes, vec![(pid, true)]);
        let _ = child.wait();
    }

    #[test]
    fn kill_rejects_invalid_signal() {
        assert!(kill_pids(&[999_999], "9; id").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parse_proc_net_tcp_sample() {
        let sample = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 54321 1 0000000000000000 100 0 0 10 0\n";
        let inodes = parse_proc_net_inodes(sample, 8080);
        assert!(inodes.contains(&54321));
        assert!(parse_proc_net_inodes(sample, 9090).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn extract_ss_pids_parses_multiple() {
        let line = r#"LISTEN 0 128 0.0.0.0:8080 0.0.0.0:* users:(("python",pid=42,fd=3),("worker",pid=99,fd=4))"#;
        assert_eq!(extract_ss_pids(line), vec![42, 99]);
    }
}
