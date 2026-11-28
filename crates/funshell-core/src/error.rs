//! funshell 核心错误类型。

use thiserror::Error;

/// `funshell-core` 统一错误类型。
#[derive(Debug, Error)]
pub enum FunShellError {
    /// 无效的信号名称或编号。
    #[error("invalid signal: {0}")]
    InvalidSignal(String),

    /// IO 错误。
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, FunShellError>;
