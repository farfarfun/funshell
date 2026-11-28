//! funshell 的 Python 扩展模块（PyO3）。
//!
//! 将 `funshell-core` 的命令执行、进程发现与进程终止能力暴露给 Python，Python 侧零运行时依赖。

use std::path::PathBuf;

use funshell_core::{
    kill_process as core_kill_process, run_shell as core_run_shell,
    run_shell_list as core_run_shell_list, FunShellError, ProcInfo as CoreProcInfo,
    ProcessFinder as CoreProcessFinder, RunOptions,
};
use pyo3::exceptions::{PyIOError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

fn to_py_err(err: FunShellError) -> PyErr {
    match err {
        FunShellError::InvalidSignal(_) => PyValueError::new_err(err.to_string()),
        FunShellError::Io(io_err) => PyIOError::new_err(io_err.to_string()),
    }
}

fn extract_patterns(obj: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    if let Ok(single) = obj.extract::<String>() {
        return Ok(vec![single]);
    }
    let iter = obj.try_iter()?;
    let mut out = Vec::new();
    for item in iter {
        out.push(item?.extract::<String>()?);
    }
    Ok(out)
}

/// 进程的标识、命令和可选监听端口信息。
#[pyclass(name = "ProcInfo", from_py_object)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct PyProcInfo {
    #[pyo3(get, set)]
    pid: u32,
    #[pyo3(get, set)]
    name: String,
    #[pyo3(get, set)]
    cmd: String,
    #[pyo3(get, set)]
    port: Option<u16>,
}

impl From<CoreProcInfo> for PyProcInfo {
    fn from(info: CoreProcInfo) -> Self {
        Self {
            pid: info.pid,
            name: info.name,
            cmd: info.cmd,
            port: info.port,
        }
    }
}

impl From<&PyProcInfo> for CoreProcInfo {
    fn from(info: &PyProcInfo) -> Self {
        CoreProcInfo::new(info.pid, info.name.clone(), info.cmd.clone(), info.port)
    }
}

#[pymethods]
impl PyProcInfo {
    #[new]
    #[pyo3(signature = (pid, name, cmd, port = None))]
    fn new(pid: u32, name: String, cmd: String, port: Option<u16>) -> Self {
        Self {
            pid,
            name,
            cmd,
            port,
        }
    }

    fn __str__(&self) -> String {
        CoreProcInfo::from(self).to_string()
    }

    fn __repr__(&self) -> String {
        match self.port {
            Some(p) => format!(
                "ProcInfo(pid={}, name={:?}, cmd={:?}, port={})",
                self.pid, self.name, self.cmd, p
            ),
            None => format!(
                "ProcInfo(pid={}, name={:?}, cmd={:?}, port=None)",
                self.pid, self.name, self.cmd
            ),
        }
    }

    fn __eq__(&self, other: &Self) -> bool {
        self == other
    }
}

/// 按进程名或端口查找进程，并可链式调用 `kill()`。
#[pyclass(name = "ProcessFinder")]
struct PyProcessFinder {
    inner: CoreProcessFinder,
}

#[pymethods]
impl PyProcessFinder {
    #[new]
    fn new() -> Self {
        Self {
            inner: CoreProcessFinder::new(),
        }
    }

    #[getter]
    fn procs(&self) -> Vec<PyProcInfo> {
        self.inner.procs.iter().cloned().map(Into::into).collect()
    }

    #[setter]
    fn set_procs(&mut self, procs: Vec<PyProcInfo>) {
        self.inner.procs = procs.iter().map(CoreProcInfo::from).collect();
    }

    #[pyo3(signature = (patterns = None))]
    fn find_by_name<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        patterns: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed = match patterns {
            None => None,
            Some(obj) => Some(extract_patterns(&obj)?),
        };
        let inner = &mut slf.inner;
        py.detach(|| {
            inner.find_by_name(parsed.as_deref());
        });
        Ok(slf)
    }

    fn find_by_port<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        port: u16,
    ) -> PyRefMut<'py, Self> {
        let inner = &mut slf.inner;
        py.detach(|| {
            inner.find_by_port(port);
        });
        slf
    }

    #[pyo3(signature = (*, procs = None, pids = None, sig = "9"))]
    fn kill(
        &self,
        py: Python<'_>,
        procs: Option<Vec<PyProcInfo>>,
        pids: Option<Vec<u32>>,
        sig: &str,
    ) -> PyResult<Vec<(u32, bool)>> {
        let core_procs: Option<Vec<CoreProcInfo>> =
            procs.map(|list| list.iter().map(CoreProcInfo::from).collect());
        let sig_owned = sig.to_string();
        let res = py.detach(|| {
            self.inner
                .kill(core_procs.as_deref(), pids.as_deref(), &sig_owned)
        });
        res.map_err(to_py_err)
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __bool__(&self) -> bool {
        !self.inner.is_empty()
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let items: Vec<PyProcInfo> = self.procs();
        let list = PyList::new(py, items)?;
        let iter = list.call_method0("__iter__")?;
        Ok(iter.unbind())
    }
}

/// 执行单条 shell 命令。
#[pyfunction]
#[pyo3(signature = (command, printf = true, *, cwd = None, timeout = None, encoding = "utf-8"))]
fn run_shell(
    py: Python<'_>,
    command: &str,
    printf: bool,
    cwd: Option<PathBuf>,
    timeout: Option<f64>,
    encoding: &str,
) -> String {
    let command_owned = command.to_string();
    let encoding_owned = encoding.to_string();
    py.detach(move || {
        let opts = RunOptions {
            printf,
            cwd: cwd.as_deref(),
            timeout,
            encoding: &encoding_owned,
        };
        core_run_shell(&command_owned, &opts)
    })
}

/// 批量执行多条 shell 命令，命令之间使用 `&&` 连接。
#[pyfunction]
#[pyo3(signature = (command_list, printf = true, *, cwd = None, timeout = None, encoding = "utf-8"))]
fn run_shell_list(
    py: Python<'_>,
    command_list: Vec<String>,
    printf: bool,
    cwd: Option<PathBuf>,
    timeout: Option<f64>,
    encoding: &str,
) -> String {
    let encoding_owned = encoding.to_string();
    py.detach(move || {
        let opts = RunOptions {
            printf,
            cwd: cwd.as_deref(),
            timeout,
            encoding: &encoding_owned,
        };
        core_run_shell_list(&command_list, &opts)
    })
}

/// 按进程名和/或端口号查找并终止进程。
#[pyfunction]
#[pyo3(signature = (port = None, name = None, *, sig = "9"))]
fn kill_process(
    py: Python<'_>,
    port: Option<u16>,
    name: Option<Bound<'_, PyAny>>,
    sig: &str,
) -> PyResult<Vec<(u32, bool)>> {
    let parsed_names = match name {
        None => None,
        Some(obj) => Some(extract_patterns(&obj)?),
    };
    let sig_owned = sig.to_string();
    let res = py.detach(|| core_kill_process(port, parsed_names.as_deref(), &sig_owned));
    res.map_err(to_py_err)
}

#[pymodule]
fn _funshell(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let _ = pyo3_log::try_init();
    m.add_class::<PyProcInfo>()?;
    m.add_class::<PyProcessFinder>()?;
    m.add_function(wrap_pyfunction!(run_shell, m)?)?;
    m.add_function(wrap_pyfunction!(run_shell_list, m)?)?;
    m.add_function(wrap_pyfunction!(kill_process, m)?)?;
    Ok(())
}
