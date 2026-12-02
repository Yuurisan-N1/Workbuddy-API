use std::fmt;

#[derive(Debug)]
pub enum AppError {
    Config(String),
    Http(String),
    Json(String),
    Io(String),
    Upstream(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::Config(msg) => write!(f, "{}", msg),
            AppError::Http(msg) => write!(f, "{}", msg),
            AppError::Upstream(msg) => write!(f, "{}", msg),
            AppError::Json(msg) => write!(f, "{}", msg),
            AppError::Io(msg) => write!(f, "{}", msg),
        }
    }
}

impl std::error::Error for AppError {}

impl AppError {
    pub fn config(msg: String) -> Self {
        AppError::Config(msg)
    }

    pub fn http(msg: String) -> Self {
        AppError::Http(msg)
    }

    pub fn upstream(msg: String) -> Self {
        AppError::Upstream(msg)
    }

    pub fn json(msg: String) -> Self {
        AppError::Json(msg)
    }

    pub fn io(msg: String) -> Self {
        AppError::Io(msg)
    }
}
