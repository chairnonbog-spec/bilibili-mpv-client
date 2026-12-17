use serde::{ser::SerializeStruct, Serialize, Serializer};

/// 应用统一错误类型，可直接作为 Tauri command 的 Err 返回（前端拿到 code+message）
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("网络请求失败: {0}")]
    Http(#[from] reqwest::Error),
    #[error("接口返回错误: code={code} {message}")]
    Bili { code: i64, message: String },
    #[error("数据解析失败: {0}")]
    Parse(String),
    #[error("播放器错误: {0}")]
    Player(String),
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON 序列化错误: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Tauri 错误: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("message", &self.to_string())?;
        state.serialize_field("code", &self.code())?;
        state.end()
    }
}

impl AppError {
    fn code(&self) -> &'static str {
        match self {
            AppError::Http(_) => "HTTP_ERROR",
            AppError::Bili { .. } => "BILI_API_ERROR",
            AppError::Parse(_) => "PARSE_ERROR",
            AppError::Player(_) => "PLAYER_ERROR",
            AppError::Io(_) => "IO_ERROR",
            AppError::Json(_) => "JSON_ERROR",
            AppError::Tauri(_) => "TAURI_ERROR",
            AppError::Other(_) => "OTHER",
        }
    }

    pub fn parse(msg: impl Into<String>) -> Self {
        AppError::Parse(msg.into())
    }

    pub fn player(msg: impl Into<String>) -> Self {
        AppError::Player(msg.into())
    }

    pub fn other(msg: impl Into<String>) -> Self {
        AppError::Other(msg.into())
    }
}

pub type AppResult<T> = Result<T, AppError>;
