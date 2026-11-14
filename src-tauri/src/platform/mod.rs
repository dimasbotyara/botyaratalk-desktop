//! Платформенные надстройки над WebView.
//!
//! Общая задача: разрешить загрузку HTTPS-страницы с самоподписанным
//! сертификатом локального сервера.
//!
//! | платформа | механизм |
//! |-----------|----------|
//! | Linux     | `WebKitWebContext::set_tls_errors_policy(Ignore)` + `load-failed-with-tls-errors` |
//! | Windows   | флаг WebView2 `--ignore-certificate-errors` (см. `windows.rs`) |
//! | macOS     | `NSAppTransportSecurity` в Info.plist бандла (см. README) |
//!
//! Linux-ветка включается только когда сервер действительно по HTTPS и в
//! конфиге включено `allow_invalid_certificates` — «игнорировать всё» на
//! уровне процесса мы не включаем без нужды.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{
    configure_graphics_from_env, install_media_settings, install_self_signed_tls_policy,
    webkit_version_string, MEDIA_WARMUP_JS,
};

/// Linux: см. `linux.rs` — WebKitGTK не показывает устройства, пока странице
/// один раз не разрешили `getUserMedia`. Другие платформы в прогреве не
/// нуждаются (там сработал бы настоящий системный диалог разрешения).
#[cfg(not(target_os = "linux"))]
pub const MEDIA_WARMUP_JS: &str = "";

/// Дождаться, пока нативные настройки WebView применятся.
///
/// `with_webview()` ставит настройки **асинхронно** — в очередь главного
/// потока GTK. Если начать навигацию сразу, WebView успевает запросить
/// страницу раньше, чем появится TLS-политика: пользователь видит
/// «Unacceptable TLS certificate» на самоподписанном серте. Поэтому
/// перед загрузкой сервера ждём подтверждения от нативных настроек.
/// Выставить переменные окружения графики до старта WebView.
#[cfg(not(target_os = "linux"))]
pub fn configure_graphics_from_env() {}

/// Дождаться, пока нативные настройки WebView применятся.
pub fn wait_ready(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        crate::platform::linux::wait_webkit_settings(window);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
    }
}

/// Windows: WebView2 включает WebRTC всегда (`RTCPeerConnection` есть по
/// умолчанию), медиа-разрешения приходят через `on_permission_request`.
/// macOS: WKWebView тоже включает WebRTC сам.
#[cfg(not(target_os = "linux"))]
#[allow(unused_variables)]
pub fn install_media_settings(window: &tauri::WebviewWindow) {}

#[cfg(not(target_os = "linux"))]
#[allow(unused_variables)]
pub fn install_self_signed_tls_policy(window: &tauri::WebviewWindow, server: &str) {
    // Windows: всё сделано в `windows.rs` через `additional_browser_args`.
    // macOS: сертификат разрешается на уровне Info.plist.
}

/// Linux: зарегистрировать `.desktop`, чтобы `notify-send`/libnotify показывали
/// имя и иконку приложения в тостах. Без этого KDE/GNOME рисуют «безымянное»
/// уведомление с пустой иконкой.
///
/// Файл кладём в `$XDG_DATA_HOME/applications` (перезаписываем при каждом
/// старте — так он не устареет после обновления приложения).
#[cfg(target_os = "linux")]
pub fn linux_desktop_entry(app: &tauri::AppHandle) -> std::io::Result<()> {
    use std::io::Write;
    // `AppHandle::path()` объявлен в трейте `Manager`.
    use tauri::Manager as _;

    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".local/share"))
        });
    let Some(data_home) = data_home else {
        return Ok(());
    };

    let apps_dir = data_home.join("applications");
    std::fs::create_dir_all(&apps_dir)?;

    // Иконку берём из ресурсов бандла (tauri.conf.json → bundle.resources),
    // а если запущены как `cargo run` — из исходников.
    let icon_path = app
        .path()
        .resolve("icons/tray/mic-on.png", tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|path| path.exists())
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icons/128x128.png")
        });

    let exec = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "botyaratalk".to_string());

    let entry = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=botyaratalk\n\
         Comment=LAN messenger\n\
         Exec=\"{exec}\"\n\
         Icon={icon}\n\
         Terminal=false\n\
         StartupWMClass=botyaratalk\n\
         Categories=Network;Chat;\n",
        exec = exec,
        icon = icon_path.display()
    );

    let path = apps_dir.join("chat.botyaratalk.desktop");
    let mut file = std::fs::File::create(&path)?;
    file.write_all(entry.as_bytes())?;
    log::debug!("desktop-entry: {}", path.display());
    Ok(())
}
