//! Общее состояние приложения, которым пользуются команды, трей и хоткей.

use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::menu::MenuItem;
use tauri::tray::TrayIcon;
use tauri::{AppHandle, WebviewWindow};

use crate::config::{AppConfig, ConfigStore};

/** Выставили ли мы `enable-webrtc` (не значит, что WebRTC реально есть). */
pub static WEBRTC_SETTING: AtomicBool = AtomicBool::new(false);

/// Состояние микрофона. Живёт в Rust, чтобы иконка трея менялась мгновенно,
/// без похода в WebView (и оставалась верной, даже если страница перезагрузилась).
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct MicState {
    pub on: bool,
    /// Unix-время последнего изменения (мс) — для логов и `app_info`.
    pub changed_at_ms: u64,
}

impl MicState {
    pub fn set(on: bool) -> Self {
        Self {
            on,
            changed_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        }
    }
}

/// Рукоятки трея, которые нужно менять из команд и хоткея.
pub struct TrayHandles {
    pub icon: TrayIcon,
    pub mic_item: MenuItem<tauri::Wry>,
    pub ptt_item: MenuItem<tauri::Wry>,
}

pub struct AppState {
    /// Конфигурация. `None` — первый запуск, адрес ещё не задан.
    pub config: RwLock<Option<AppConfig>>,
    pub store: ConfigStore,
    pub mic: RwLock<MicState>,
    /// Рукоятки трея: появляются после создания иконки в `setup`.
    pub tray: Mutex<Option<TrayHandles>>,
    /// `AppHandle` — чтобы менять иконку из команд, где есть только `State`.
    pub app: Option<AppHandle>,
    /// Главное окно (WebView с удалённой страницей).
    pub main_window: Mutex<Option<WebviewWindow>>,
    /// Окно первичной настройки.
    pub setup_window: Mutex<Option<WebviewWindow>>,
    /// Причина, по которой сервер не открылся (показывается на экране настройки).
    pub startup_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(config: Option<AppConfig>, store: ConfigStore) -> Self {
        Self {
            config: RwLock::new(config),
            store,
            mic: RwLock::new(MicState::default()),
            tray: Mutex::new(None),
            app: None,
            main_window: Mutex::new(None),
            setup_window: Mutex::new(None),
            startup_error: Mutex::new(None),
        }
    }

    pub fn config(&self) -> Option<AppConfig> {
        self.config.read().expect("config poisoned").clone()
    }

    pub fn require_config(&self) -> Result<AppConfig, crate::error::AppError> {
        self.config().ok_or(crate::error::AppError::NotConfigured)
    }

    pub fn write_config(&self, config: AppConfig) -> Result<(), crate::error::AppError> {
        self.store.save(&config)?;
        *self.config.write().expect("config poisoned") = Some(config);
        Ok(())
    }

    pub fn mic(&self) -> MicState {
        *self.mic.read().expect("mic poisoned")
    }

    pub fn set_mic(&self, on: bool) -> MicState {
        let next = MicState::set(on);
        *self.mic.write().expect("mic poisoned") = next;
        next
    }

    pub fn set_app_handle(&mut self, app: AppHandle) {
        self.app = Some(app);
    }

    pub fn set_startup_error(&self, message: impl Into<String>) {
        *self.startup_error.lock().expect("poisoned") = Some(message.into());
    }

    pub fn take_startup_error(&self) -> Option<String> {
        self.startup_error.lock().expect("poisoned").take()
    }
}
