//! Единый тип ошибки для команд, которые вызывает WebView.
//!
//! Tauri сериализует `Err` команды в промис-реджект на стороне JS, поэтому
//! важно возвращать не «внутренний» Debug-текст, а понятное сообщение.
//! Ключи (`invalid_address`, `not_configured`, ...) фронтенд переводит на
//! свой язык — см. `src/ipc.js`.

use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("адрес не похож на IP или домен: {0}")]
    InvalidAddress(String),

    #[error("сервер не настроен: сначала укажите адрес на экране настройки")]
    NotConfigured,

    #[error("нет доступа к файлу конфигурации: {0}")]
    Config(String),

    #[error("операция недоступна: {0}")]
    Unsupported(String),

    #[error("системная ошибка: {0}")]
    System(String),

    #[error("некорректные данные: {0}")]
    BadInput(String),
}

impl AppError {
    /// Стабильный машинночитаемый код — по нему фронтенд выбирает текст.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidAddress(_) => "invalid_address",
            Self::NotConfigured => "not_configured",
            Self::Config(_) => "config_io",
            Self::Unsupported(_) => "unsupported",
            Self::System(_) => "system",
            Self::BadInput(_) => "bad_input",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::Config(value.to_string())
    }
}
