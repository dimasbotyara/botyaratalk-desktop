//! Сборка: генерируем ACL-манифест приложения и встраиваем ресурсы.
//!
//! `app_manifest(...).commands(...)` — единственный способ дать WebView
//! право вызывать НАШИ команды (`mic_state`, `notify` и т.д.). Без манифеста
//! Tauri работает в «режиме совместимости» и разрешает кастомные команды
//! любому origin'у из capability — нам такой режим не нужен, поэтому ACL
//! описан явно, а права выдаются точечно (см. `src-tauri/capabilities/`).

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "mic_state",
                "mic_state_sync",
                "notify",
                "notification_support",
                "app_info",
                "open_external",
                "setup_save",
                "setup_state",
                "setup_test",
                "server_retry",
                "webrtc_report",
                "audio_inputs",
                "set_default_audio_input",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
