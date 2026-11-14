//! botyaratalk-desktop — Tauri-оболочка вокруг веб-клиента botyaratalk.
//!
//! Архитектура «Remote URL»: UI не копируется в бандл, а загружается с
//! локального сервера (см. `config.rs`). Rust отвечает за то, чего браузерная
//! вкладка не умеет:
//!
//! * экран первичной настройки адреса сервера → `windows::open_setup_window`;
//! * загрузка HTTPS с самоподписанным сертом → `platform::*` и `windows.rs`;
//! * системный трей с индикатором микрофона → `tray.rs`;
//! * глобальный хоткей (Ctrl+Shift+M и push-to-talk) → `hotkey.rs`;
//! * нативные уведомления → `commands::notify`.
//!
//! WebView присылает состояние микрофона командой `mic_state`, Rust в ответ
//! меняет иконку трея; обратное направление — события `botyaratalk://hotkey/*`.

mod commands;
mod config;
mod error;
mod events;
mod hotkey;
mod platform;
mod state;
mod tray;
mod webrtc;
mod windows;

use tauri::{Manager, RunEvent};

use config::{AppConfig, ConfigStore};
use state::AppState;

/// Точка входа (вызывается из `main.rs`).
pub fn run() {
    init_logging();

    // Самая первая строка после логов: WebKit читает переменные окружения
    // графики один раз, при инициализации. Опоздаем — обход не подействует.
    platform::configure_graphics_from_env();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|_app, _shortcut, _event| {
                    // Вся логика — в `hotkey::register` через on_shortcut;
                    // глобальный обработчик нужен только чтобы плагин
                    // корректно инициализировался до регистрации.
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::mic_state,
            commands::mic_state_sync,
            commands::notify,
            commands::notification_support,
            commands::app_info,
            commands::open_external,
            commands::setup_state,
            commands::setup_save,
            commands::setup_test,
            commands::server_retry,
            commands::webrtc_report,
            commands::audio_inputs,
            commands::set_default_audio_input,
        ])
        .setup(|app| {
            setup(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("не удалось собрать Tauri-приложение")
        .run(|_app, event| {
            // Закрытие всех окон не завершает приложение: оно живёт в трее,
            // пока пользователь не выберет «Выход».
            if let RunEvent::ExitRequested { api, code, .. } = &event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}

fn init_logging() {
    // RUST_LOG=debug — подробный лог Tauri и нашего кода
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_millis()
        .init();
    log::info!(
        "botyaratalk-desktop {} (Tauri {})",
        env!("CARGO_PKG_VERSION"),
        tauri::VERSION
    );
}

fn setup(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("app_config_dir недоступен: {e}"))?;
    std::fs::create_dir_all(&config_dir)?;
    log::info!("конфиг: {}", config_dir.join("config.json").display());

    let store = ConfigStore::new(&config_dir);
    let loaded = match store.load() {
        Ok(config) => config,
        Err(error) => {
            log::error!("конфиг не читается: {error}");
            None
        }
    };

    let mut app_state = AppState::new(loaded.clone(), store);
    app_state.set_app_handle(app.clone());
    app.manage(app_state);

    // Linux: .desktop-файл нужен, чтобы системные уведомления показывали имя
    // и иконку приложения, а не «python» или пустую строку.
    #[cfg(target_os = "linux")]
    if let Err(error) = platform::linux_desktop_entry(app) {
        log::warn!("не удалось создать .desktop для уведомлений: {error}");
    }

    tray::create(app)?;

    match loaded {
        Some(config) => start_main(app, config),
        None => {
            log::info!("первый запуск: показываю экран настройки");
            windows::open_setup_window(app)?;
        }
    }

    Ok(())
}

/// Открыть главное окно и навесить на него всё, что требует живого WebView.
fn start_main(app: &tauri::AppHandle, config: AppConfig) {
    // Хоткей регистрируем до открытия окна: если комбинация занята, ошибка
    // уйдёт в состояние и покажется настройкой.
    hotkey::register(app, &config.shortcut);

    // Хуки (закрытие в трей, TLS, WebRTC) ставит сам `open_main_window` —
    // чтобы они работали и при первом запуске через экран настройки.
    match windows::open_main_window(app, &config.server, &config.lang) {
        Ok(()) => {}
        Err(error) => {
            log::error!("не удалось открыть сервер {}: {error}", config.server);
            if let Some(state) = app.try_state::<AppState>() {
                state.set_startup_error(format!(
                    "Не удалось открыть {}: {error}. Проверьте адрес и доступность сервера.",
                    config.server
                ));
            }
            let _ = windows::open_setup_window(app);
        }
    }
}
