use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("无效输入: {0}")]
    InvalidInput(String),

    #[error("路径不安全或超出分享边界: {0}")]
    PathSecurity(String),

    #[error("未找到资源: {0}")]
    NotFound(String),

    #[error("无访问权限: {0}")]
    Unauthorized(String),

    #[error("请求过于频繁，请稍后再试")]
    RateLimited,

    #[error("服务或网络错误: {0}")]
    Network(String),

    #[error("数据库错误: {0}")]
    Storage(#[from] rusqlite::Error),

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("内部错误: {0}")]
    Internal(String),
}

#[derive(Debug, Serialize)]
pub struct CommandErrorPayload {
    pub code: &'static str,
    pub message: String,
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        err.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;
