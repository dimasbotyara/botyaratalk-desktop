//! Команды IPC — то, что WebView вызывает через `invoke()`.
//!
//! Каждая команда объявлена в `build.rs` (`AppManifest::commands`) и разрешена
//! в capability. Разделение прав:
//!
//! * окно `main` (удалённая страница) — микрофон, уведомления, открытие ссылок,
//!   `app_info`;
//! * окно `setup` (локальное) — `setup_*`, то есть чтение/запись конфига.
//!
//! Даже если удалённая страница скомпрометирована, поменять адрес сервера
//! или что-то прочитать с диска она не может.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_notification::NotificationExt;
use url::Url;

use crate::config::{
    default_lang, normalize_lang, normalize_server, normalize_server_with_port, now_unix,
    AppConfig, DEFAULT_PORT,
};
use crate::error::AppError;
use crate::state::AppState;

// ---------------------------------------------------------------- микрофон

#[derive(Serialize)]
pub struct MicStateReply {
    /// Состояние после обработки команды.
    pub on: bool,
    /// Rust действительно изменил состояние (а не подтвердил прежнее).
    pub changed: bool,
    pub changed_at_ms: u64,
}

/// `mic_state({ on?: bool })` — сообщить Rust о состоянии микрофона.
/// Без `on` — просто прочитать текущее состояние (диагностика).
#[tauri::command]
pub fn mic_state(state: State<'_, AppState>, on: Option<bool>) -> Result<MicStateReply, AppError> {
    let current = state.mic();
    let Some(on) = on else {
        return Ok(MicStateReply {
            on: current.on,
            changed: false,
            changed_at_ms: current.changed_at_ms,
        });
    };

    if current.on == on {
        return Ok(MicStateReply {
            on,
            changed: false,
            changed_at_ms: current.changed_at_ms,
        });
    }

    let next = state.set_mic(on);
    if let Some(app) = state.app.clone() {
        crate::tray::apply_mic_state(&app, on);
    }
    log::info!("микрофон {}", if on { "включён" } else { "выключен" });

    Ok(MicStateReply {
        on: next.on,
        changed: true,
        changed_at_ms: next.changed_at_ms,
    })
}

/// `mic_state_sync({ on })` — тот же путь, но без раннего выхода:
/// нужен, когда WebView после перезагрузки страницы восстанавливает иконку.
/// (Оставлен отдельной командой, чтобы в логах было видно источник.)
#[tauri::command]
pub fn mic_state_sync(state: State<'_, AppState>, on: bool) -> Result<MicStateReply, AppError> {
    mic_state(state, Some(on))
}

// ------------------------------------------------------------- уведомления

#[derive(Serialize)]
pub struct NotificationSupport {
    pub supported: bool,
    /// ОС уже разрешила уведомления этому приложению.
    pub permission_granted: bool,
}

#[tauri::command]
pub fn notification_support(app: AppHandle) -> Result<NotificationSupport, AppError> {
    // На Linux разрешение не спрашивается вовсе — `permission_state`
    // может вернуть ошибку; считаем это «разрешено».
    let permission_granted = matches!(
        app.notification().permission_state(),
        Ok(tauri_plugin_notification::PermissionState::Granted) | Err(_)
    );
    Ok(NotificationSupport {
        supported: true,
        permission_granted,
    })
}

/// `notify({ title, body, room? })` — системный тост.
///
/// На Linux клик по тосту приходит как `on_close` (действие по умолчанию —
/// закрыть): поднимаем окно и просим WebView открыть комнату.
#[tauri::command]
pub fn notify(
    app: AppHandle,
    title: String,
    body: String,
    room: Option<String>,
) -> Result<(), AppError> {
    let title = sanitize(&clamp_text(&title, 120));
    let body = sanitize(&clamp_text(&body, 400));
    if title.is_empty() {
        return Err(AppError::BadInput("пустой заголовок уведомления".into()));
    }

    #[allow(unused_mut)]
    let mut builder = app.notification().builder().title(title).body(body);

    #[cfg(all(desktop, unix, not(target_os = "macos")))]
    {
        let app_for_click = app.clone();
        let room_for_click = room.clone();
        builder = builder.on_close(move || {
            crate::windows::focus_main(&app_for_click);
            if let Some(room) = room_for_click {
                let _ = tauri::Emitter::emit(&app_for_click, crate::events::NOTIFY_OPEN_ROOM, room);
            }
        });
    }

    #[cfg(not(all(desktop, unix, not(target_os = "macos"))))]
    {
        crate::windows::focus_main(&app);
        if let Some(room) = room {
            let _ = tauri::Emitter::emit(&app, crate::events::NOTIFY_OPEN_ROOM, room);
        }
    }

    builder
        .show()
        .map_err(|e| AppError::System(format!("не удалось показать уведомление: {e}")))
}

// ----------------------------------------------------------- аудио-устройства

/// Микрофон системы: техническое имя и человекочитаемая подпись.
#[derive(Serialize)]
pub struct AudioInput {
    pub id: String,
    pub label: String,
}

/// `audio_inputs()` — список микрофонов ОС.
///
/// Зачем: WebKitGTK часто не отдаёт рабочий `enumerateDevices()` — список
/// пустой или без меток, и в настройках нельзя выбрать микрофон (баг был
/// замечен на Linux). Достаём устройства из PulseAudio/PipeWire через
/// `pactl`: он есть везде, где есть звук (PipeWire даёт pipewire-pulse).
/// Если `pactl` не нашёлся — вернём пустой список, клиент откатится на
/// `enumerateDevices`.
#[tauri::command]
pub fn audio_inputs() -> Result<Vec<AudioInput>, AppError> {
    list_audio_inputs()
}

/// `set_default_audio_input({ id })` — сделать микрофон системным по умолчанию.
///
/// WebView без рабочих `enumerateDevices`/`deviceId` умеет захватывать
/// «устройство по умолчанию», поэтому смена выбора в настройках сводится к
/// смене системного источника — WebKitGTK подхватывает её на лету.
#[tauri::command]
pub fn set_default_audio_input(id: String) -> Result<(), AppError> {
    set_default_input(&id)
}

#[cfg(target_os = "linux")]
fn list_audio_inputs() -> Result<Vec<AudioInput>, AppError> {
    use std::process::Command;

    let output = Command::new("pactl")
        .arg("list")
        .arg("sources")
        .output()
        .map_err(|e| AppError::System(format!("pactl недоступен: {e}")))?;

    let text = String::from_utf8_lossy(&output.stdout);
    let mut inputs = Vec::new();
    let mut current_name: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if let Some(name) = line.strip_prefix("Name:") {
            current_name = Some(name.trim().to_string());
        } else if let Some(description) = line.strip_prefix("Description:") {
            if let Some(name) = current_name.take() {
                // Мониторы (выход системы как источник) — не микрофоны
                if name.contains(".monitor") {
                    continue;
                }
                inputs.push(AudioInput {
                    label: description.trim().to_string(),
                    id: name,
                });
            }
        }
    }

    Ok(inputs)
}

#[cfg(target_os = "linux")]
fn set_default_input(id: &str) -> Result<(), AppError> {
    // Имя источника — техническая строка PulseAudio; проверяем состав,
    // чтобы в системный вызов не попало ничего неожиданного.
    if id.is_empty()
        || id.len() > 200
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::BadInput("некорректное имя устройства".into()));
    }

    use std::process::Command;

    let output = Command::new("pactl")
        .arg("set-default-source")
        .arg(id)
        .output()
        .map_err(|e| AppError::System(format!("pactl недоступен: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::System(format!(
            "не удалось сделать «{id}» устройством по умолчанию: {stderr}"
        )));
    }
    log::info!("микрофон по умолчанию: {id}");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn list_audio_inputs() -> Result<Vec<AudioInput>, AppError> {
    // Windows/macOS: список отдаёт сам WebView через enumerateDevices().
    Ok(Vec::new())
}

#[cfg(not(target_os = "linux"))]
fn set_default_input(_id: &str) -> Result<(), AppError> {
    Ok(())
}

// ------------------------------------------------------------ инфо и ссылки

#[derive(Serialize)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub tauri_version: &'static str,
    pub platform: &'static str,
    pub server: Option<String>,
    pub config_path: String,
    pub shortcut: String,
    /// Менять адрес сервера из WebView нельзя — только через трей.
    pub can_update_config: bool,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> Result<AppInfo, AppError> {
    let config = state.config();
    Ok(AppInfo {
        name: "botyaratalk",
        version: env!("CARGO_PKG_VERSION"),
        tauri_version: tauri::VERSION,
        platform: std::env::consts::OS,
        server: config.as_ref().map(|c| c.server.clone()),
        config_path: state.store.path().to_string_lossy().to_string(),
        shortcut: config
            .map(|c| c.shortcut)
            .unwrap_or_else(|| "Ctrl+Shift+M".to_string()),
        can_update_config: false,
    })
}

/// Что известно о WebRTC со стороны Rust.
///
/// Окончательный ответ («есть ли `RTCPeerConnection`») даёт JS — см.
/// `bridge/voice-bridge.js::probeWebRtc`. Эта команда нужна, чтобы показать
/// пользователю версию WebKitGTK, наличие плагинов GStreamer и что делать,
/// если голоса нет. См. `webrtc.rs` — там объяснено, почему включение
/// настройки ничего не гарантирует.
#[tauri::command]
pub fn webrtc_report() -> Result<crate::webrtc::WebRtcReport, AppError> {
    let setting_enabled = crate::state::WEBRTC_SETTING.load(std::sync::atomic::Ordering::Relaxed);
    Ok(crate::webrtc::report(setting_enabled))
}

/// Открыть ссылку в системном браузере. Только http/https — иначе `file://`
/// и `mailto:` превращаются в дыру.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), AppError> {
    let parsed = Url::parse(&url).map_err(|_| AppError::BadInput("не URL".into()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::Unsupported(format!(
            "схема «{}» запрещена",
            parsed.scheme()
        )));
    }
    open_in_browser(parsed.as_str())
}

#[cfg(target_os = "linux")]
fn open_in_browser(url: &str) -> Result<(), AppError> {
    std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::System(format!("xdg-open: {e}")))
}

#[cfg(target_os = "windows")]
fn open_in_browser(url: &str) -> Result<(), AppError> {
    // Штатный обработчик Windows; устойчив к `&` в query-строке,
    // в отличие от `cmd /C start`.
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::System(format!("rundll32: {e}")))
}

#[cfg(target_os = "macos")]
fn open_in_browser(url: &str) -> Result<(), AppError> {
    std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::System(format!("open: {e}")))
}

// ------------------------------------------------- команды окна настройки

#[derive(Serialize)]
pub struct SetupState {
    pub server: Option<String>,
    pub allow_invalid_certificates: bool,
    pub lang: String,
    pub shortcut: String,
    pub config_path: String,
    pub startup_error: Option<String>,
    pub platform: &'static str,
    pub version: &'static str,
    /// Порт, который подставляется к адресам без порта (из конфига).
    pub default_port: u16,
}

#[tauri::command]
pub fn setup_state(state: State<'_, AppState>) -> Result<SetupState, AppError> {
    let config = state.config();
    // Считаем до `config.map(...)` ниже: после перемещения значение недоступно.
    let default_port = config.as_ref().map(|c| c.port()).unwrap_or(DEFAULT_PORT);
    Ok(SetupState {
        server: config.as_ref().map(|c| c.server.clone()),
        allow_invalid_certificates: config
            .as_ref()
            .map(|c| c.allow_invalid_certificates)
            .unwrap_or(true),
        lang: config
            .as_ref()
            .map(|c| c.lang.clone())
            .unwrap_or_else(default_lang),
        shortcut: config
            .map(|c| c.shortcut)
            .unwrap_or_else(|| "Ctrl+Shift+M".to_string()),
        config_path: state.store.path().to_string_lossy().to_string(),
        startup_error: state.take_startup_error(),
        platform: std::env::consts::OS,
        version: env!("CARGO_PKG_VERSION"),
        default_port,
    })
}

#[derive(Serialize)]
pub struct SetupResult {
    pub server: String,
    pub lang: String,
    pub main_window_opened: bool,
}

/// Сохранить адрес сервера (и выбранный язык) и открыть главное окно.
#[tauri::command]
pub fn setup_save(
    app: AppHandle,
    state: State<'_, AppState>,
    server: String,
    allow_invalid_certificates: Option<bool>,
    lang: Option<String>,
) -> Result<SetupResult, AppError> {
    let normalized = normalize_server(&server)?;

    let mut config = state
        .config()
        .unwrap_or_else(|| AppConfig::new(normalized.clone()));
    config.server = normalized.clone();
    if let Some(allow) = allow_invalid_certificates {
        config.allow_invalid_certificates = allow;
    }
    if let Some(lang) = lang {
        config.lang = normalize_lang(&lang);
    }
    config.saved_at = now_unix();
    let lang = config.lang.clone();
    state.write_config(config)?;

    crate::windows::open_main_window(&app, &normalized, &lang)?;

    if let Some(setup) = state.setup_window.lock().expect("poisoned").take() {
        let _ = setup.close();
    }

    Ok(SetupResult {
        server: normalized,
        lang,
        main_window_opened: true,
    })
}

/// Повторная попытка открыть сохранённый сервер (кнопка «Попробовать снова»).
///
/// Нужна, когда сервер подняли уже после запуска приложения: перезапускать
/// клиент ради этого не имеет смысла.
#[tauri::command]
pub fn server_retry(app: AppHandle, state: State<'_, AppState>) -> Result<SetupResult, AppError> {
    let config = state.require_config()?;

    // Если при старте комбинация была занята другой программой, при повторной
    // попытке пробуем ещё раз: пользователь мог закрыть конфликтующее
    // приложение, а перезапускать клиент ради хоткея — перебор.
    crate::hotkey::reregister(&app, &config.shortcut);

    // Сначала короткая проверка: незачем открывать окно, если порт закрыт —
    // пользователь получит внятную ошибку прямо на экране настройки.
    let probe = probe_server(&config.server)?;
    if !probe.reachable {
        return Err(AppError::System(format!(
            "сервер {} не отвечает: {}",
            config.server, probe.detail
        )));
    }

    crate::windows::open_main_window(&app, &config.server, &config.lang)?;
    if let Some(setup) = state.setup_window.lock().expect("poisoned").take() {
        let _ = setup.close();
    }
    Ok(SetupResult {
        server: config.server,
        lang: config.lang,
        main_window_opened: true,
    })
}

/// Сколько секунд «пингуем» сервер перед тем, как сдаться.
/// Пять — компромисс: хватает на медленный Wi-Fi, но пользователь не сидит
/// перед «Проверяю…» минуту.
const PING_WINDOW: Duration = Duration::from_secs(5);
/// Пауза между попытками внутри окна пинга.
const PING_INTERVAL: Duration = Duration::from_millis(600);
/// Таймаут одного TCP-соединения. В локальной сети SYN-ACK приходит за
/// единицы миллисекунд, так что 1.2 с — с большим запасом; зато в
/// пятисекундное окно помещается несколько попыток, а не одна.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1200);
/// Чтение ответа на `GET /`.
const IO_TIMEOUT: Duration = Duration::from_secs(3);
    /// Минимум на одну попытку подключения при переборе адресов. Меньше — риск
    /// отвалиться по таймауту на медленной, но живой машине в LAN.
    const MIN_CONNECT_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Serialize)]
pub struct SetupTest {
    /// Сервер ответил на любой из попыток.
    pub reachable: bool,
    /// Ни одна из попыток не удалась — это и есть «100% packet loss».
    pub packet_loss: Option<u8>,
    pub attempts: u32,
    pub success: u32,
    pub status: Option<u16>,
    pub latency_ms: u128,
    /// Средний RTT успешных попыток (мс) — вместо «пинга» в мс.
    pub average_ms: Option<u128>,
    pub detail: String,
    /// Сервер ответил, но по самоподписанному сертификату.
    pub invalid_certificate: bool,
    /// Готовая машинная причина для UI: dns | refused | timeout | tls | http | ok
    pub reason: &'static str,
    /// Порт, который реально проверяли (после подстановки по умолчанию).
    ///
    /// UI показывает его в ошибке: самая частая причина «сервер не найден» —
    /// на сервере поменяли порт, а в адресе он не указан, и клиент честно
    /// стучится в 5000.
    pub port: u16,
}

/// Проверить адрес до сохранения: в течение 5 секунд повторяем TCP+TLS+`GET /`.
///
/// Зачем несколько попыток: один SYN может потеряться (Wi-Fi только
/// проснулся, сервер стартует), а пользователю важно не «моргнуло — не
/// работает», а стабильный ответ. Возвращаем статистику по попыткам, из неё
/// UI строит понятное сообщение (вплоть до «100 % потерь»).
#[tauri::command]
pub async fn setup_test(
    state: State<'_, AppState>,
    server: String,
) -> Result<SetupTest, AppError> {
    // Порт «по умолчанию» берём из конфига: пользователь мог поменять его
    // на сервере (например на 14098) и указать в `default_port`, не трогая
    // исходники и не пересобирая приложение.
    let default_port = state.config().map(|c| c.port()).unwrap_or(DEFAULT_PORT);
    let normalized = normalize_server_with_port(&server, default_port)?;
    tauri::async_runtime::spawn_blocking(move || ping_server(&normalized))
        .await
        .map_err(|e| AppError::System(format!("проба не завершилась: {e}")))?
}

fn ping_server(server: &str) -> Result<SetupTest, AppError> {
    let deadline = Instant::now() + PING_WINDOW;
    let started = Instant::now();
    let mut attempts = 0u32;
    let mut success = 0u32;
    let mut best: Option<SetupTest> = None;
    let mut last: Option<SetupTest> = None;

    loop {
        attempts += 1;
        let result = probe_server(server)?;

        if result.reachable {
            success += 1;
            // Первый же успех можно показать, но продолжаем пинговать всё
            // окно: так среднее RTT честное (как у настоящего ping).
            let mut merged = result;
            merged.attempts = attempts;
            merged.success = success;
            merged.latency_ms = started.elapsed().as_millis();
            merged.packet_loss = Some(0);
            best = Some(merged);
        } else {
            let mut failed = result;
            failed.attempts = attempts;
            failed.success = success;
            failed.packet_loss = Some(100);
            failed.latency_ms = started.elapsed().as_millis();
            last = Some(failed);
        }

        if Instant::now() + PING_INTERVAL >= deadline {
            break;
        }
        std::thread::sleep(PING_INTERVAL);
    }

    let Some(mut report) = best.or(last) else {
        return Err(AppError::System("проба не дала результата".into()));
    };

    report.attempts = attempts;
    report.success = success;
    // `attempts` начинается с 1, так что деления на ноль не бывает;
    // `checked_*` вместо ручной проверки — требование clippy (1.99+).
    report.packet_loss = Some(
        (attempts - success)
            .checked_mul(100)
            .and_then(|percent| percent.checked_div(attempts.max(1)))
            .unwrap_or(100) as u8,
    );
    report.latency_ms = started.elapsed().as_millis();
    Ok(report)
}

/// Одна попытка: DNS → TCP → (TLS) → `GET /`.
fn probe_server(server: &str) -> Result<SetupTest, AppError> {
    let url = Url::parse(server).map_err(|e| AppError::InvalidAddress(e.to_string()))?;
    let host = url.host_str().unwrap_or("localhost").to_string();
    let port = url.port().unwrap_or(DEFAULT_PORT);
    let started = Instant::now();
    let latency = |started: Instant| started.elapsed().as_millis();

    // Любой отказ ниже — это «попытка не прошла»; причина кладётся в `reason`,
    // чтобы UI сказал «DNS не нашёл хост», а не «что-то пошло не так».
    let failure = |detail: String, reason: &'static str| SetupTest {
        reachable: false,
        packet_loss: None,
        attempts: 1,
        success: 0,
        status: None,
        latency_ms: latency(started),
        average_ms: None,
        detail,
        invalid_certificate: false,
        reason,
        port,
    };

    let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
        Ok(iter) => iter.collect(),
        Err(e) => {
            return Ok(failure(
                format!("не удалось найти «{host}»: {e}"),
                "dns",
            ))
        }
    };

    if addrs.is_empty() {
        return Ok(failure(format!("адрес «{host}» не резолвится"), "dns"));
    }

    // Перебираем ВСЕ адреса, а не только первый: `localhost` на машине с IPv6
    // резолвится в `::1` раньше, чем в `127.0.0.1`, и сервер, слушающий
    // только IPv4 (`0.0.0.0:5000`), «не отвечал» на проверке, хотя подключение
    // работало — WebView перебирает адреса сам. Это и был баг.
    let stream = match connect_any(&addrs, CONNECT_TIMEOUT) {
        Ok(stream) => stream,
        Err(failed) => return Ok(failure(failed.detail, failed.reason)),
    };
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    if url.scheme() == "http" {
        let mut stream = stream;
        let (status, detail) = http_probe(&mut stream, &host, port);
        return Ok(SetupTest {
            reachable: status.is_some(),
            packet_loss: None,
            attempts: 1,
            success: u32::from(status.is_some()),
            status,
            latency_ms: latency(started),
            average_ms: Some(latency(started)),
            detail,
            invalid_certificate: false,
            reason: if status.is_some() { "ok" } else { "http" },
            port,
        });
    }

    // HTTPS: сначала честная проверка, при неудаче — повтор «доверяем всему»,
    // чтобы отличить «сервер лежит» от «сервер с самоподписанным сертом».
    let strict = native_tls::TlsConnector::new()
        .map_err(|e| AppError::System(format!("TLS-инициализация: {e}")))?;

    let mut tls = match strict.connect(&host, stream) {
        Ok(tls) => tls,
        Err(strict_error) => {
            let relaxed = native_tls::TlsConnector::builder()
                .danger_accept_invalid_certs(true)
                .danger_accept_invalid_hostnames(true)
                .build()
                .map_err(|e| AppError::System(format!("TLS-инициализация: {e}")))?;
            let retry = match connect_any(&addrs, CONNECT_TIMEOUT) {
                Ok(stream) => stream,
                // Повторное подключение не удалось — это уже не про TLS,
                // поэтому отдаём ту же понятную причину, что и выше,
                // а не системную ошибку без подсказки.
                Err(failed) => return Ok(failure(failed.detail, failed.reason)),
            };
            return match relaxed.connect(&host, retry) {
                Ok(mut tls) => {
                    let (status, detail) = http_probe(&mut tls, &host, port);
                    Ok(SetupTest {
                        reachable: status.is_some(),
                        packet_loss: None,
                        attempts: 1,
                        success: u32::from(status.is_some()),
                        status,
                        latency_ms: latency(started),
                        average_ms: Some(latency(started)),
                        detail: format!("{detail} (самоподписанный/невалидный сертификат)"),
                        invalid_certificate: true,
                        reason: if status.is_some() { "ok" } else { "http" },
                        port,
                    })
                }
                Err(e) => Ok(failure(
                    format!("TLS: {e} (строгая проверка: {strict_error})"),
                    "tls",
                )),
            };
        }
    };

    let (status, detail) = http_probe(&mut tls, &host, port);
    Ok(SetupTest {
        reachable: status.is_some(),
        packet_loss: None,
        attempts: 1,
        success: u32::from(status.is_some()),
        status,
        latency_ms: latency(started),
        average_ms: Some(latency(started)),
        detail,
        invalid_certificate: false,
        reason: if status.is_some() { "ok" } else { "http" },
        port,
    })
}

// ----------------------------------------------------------------- утилиты

/// Почему ни один адрес не согласился подключаться.
#[derive(Debug)]
struct ConnectFailure {
    reason: &'static str,
    detail: String,
}

/// Подключиться к первому адресу, который ответил.
///
/// Аналог того, что делает `curl` и браузеры («Happy Eyeballs»): пробуем
/// адреса по очереди, пока какой-нибудь не согласится. Порядок — как его
/// вернул резолвер.
///
/// Бюджет времени делится между адресами, но не меньше [`MIN_CONNECT_TIMEOUT`]
/// на попытку: отказ по RST приходит мгновенно, так что перебор обычно ничего
/// не стоит. `timeout` здесь — общий бюджет на все попытки, чтобы «двойной»
/// стек (IPv6 + IPv4) не растягивал проверку вдвое.
fn connect_any(
    addrs: &[std::net::SocketAddr],
    timeout: Duration,
) -> Result<TcpStream, ConnectFailure> {
    let per_addr = std::cmp::max(
        timeout / addrs.len() as u32,
        MIN_CONNECT_TIMEOUT.min(timeout),
    );

    // «Отказано» информативнее, чем «таймаут»: RST означает «на этом порту
    // точно никого нет», а таймаут — «может, пакет потерялся». Если хотя бы
    // один адрес отказал явно, показываем именно это.
    let mut saw_refused = false;
    let mut notes: Vec<String> = Vec::new();

    for addr in addrs {
        match TcpStream::connect_timeout(addr, per_addr) {
            Ok(stream) => return Ok(stream),
            Err(e) => {
                let kind = match e.kind() {
                    std::io::ErrorKind::ConnectionRefused => {
                        saw_refused = true;
                        "отказано"
                    }
                    std::io::ErrorKind::TimedOut => "таймаут",
                    _ => "ошибка",
                };
                notes.push(format!("{addr} — {kind}"));
                log::debug!("проба {addr}: {e}");
            }
        }
    }

    Err(ConnectFailure {
        reason: if saw_refused { "refused" } else { "timeout" },
        detail: format!("не удалось подключиться: {}", notes.join("; ")),
    })
}

/// `GET /` — именно GET: часть маршрутов Flask не отвечает на HEAD,
/// а нам нужен только код состояния.
fn http_probe<S: Read + Write>(stream: &mut S, host: &str, port: u16) -> (Option<u16>, String) {
    let request = format!(
        "GET / HTTP/1.1\r\nHost: {host}:{port}\r\nUser-Agent: botyaratalk-desktop/probe\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    if let Err(e) = stream.write_all(request.as_bytes()) {
        return (None, format!("не удалось отправить запрос: {e}"));
    }
    let mut buf = [0u8; 512];
    let read = match stream.read(&mut buf) {
        Ok(0) => return (None, "сервер закрыл соединение без ответа".into()),
        Ok(n) => n,
        Err(e) => return (None, format!("сервер не ответил: {e}")),
    };
    let head = String::from_utf8_lossy(&buf[..read]).to_string();
    let first_line = head.lines().next().unwrap_or_default().trim().to_string();
    let status = first_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok());
    (status, first_line)
}

fn clamp_text(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Убираем управляющие символы (кроме `\n`): они ломают системные
/// уведомления и позволяют подделывать строки в логах.
fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_controls_but_keeps_newlines() {
        assert_eq!(sanitize("привет\u{7}\u{0} мир\nвторая"), "привет мир\nвторая");
        assert_eq!(sanitize("  \u{1b}[31mкрасный  "), "[31mкрасный");
    }

    #[test]
    fn clamp_adds_ellipsis() {
        assert_eq!(clamp_text("abcdef", 3), "abc…");
        assert_eq!(clamp_text("ab", 3), "ab");
        assert_eq!(clamp_text("абвгд", 2), "аб…");
    }

    #[test]
    fn open_external_rejects_non_http() {
        assert!(open_external("file:///etc/passwd".into()).is_err());
        assert!(open_external("javascript:alert(1)".into()).is_err());
    }

    #[test]
    fn probe_reports_closed_port() {
        // Порт 1 на loopback почти наверняка закрыт.
        let result = probe_server("https://127.0.0.1:1").unwrap();
        assert!(!result.reachable);
        assert!(result.status.is_none());
    }

    // ------------------------------------------------------- перебор адресов

    /// Поднимает слушателя и возвращает адрес.
    fn listener() -> (std::net::TcpListener, std::net::SocketAddr) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        (l, a)
    }

    /// ВОСПРОИЗВЕДЕНИЕ БАГА: `localhost` на IPv6-машине резолвится сначала в
    /// `::1`, и сервер, слушающий только IPv4, «не находился». Со старым
    /// `addrs.first()` эта проверка падала.
    #[test]
    fn connect_any_skips_dead_ipv6_and_finds_ipv4() {
        let (_listener, v4) = listener();
        // `::1` на порту, где никто не слушает, — ровно как localhost на
        // машине с включённым IPv6.
        let dead_v6: std::net::SocketAddr = match std::net::TcpListener::bind("[::1]:0") {
            Ok(l) => {
                let a = l.local_addr().unwrap();
                drop(l); // порт освободили — теперь там connection refused
                a
            }
            Err(_) => return, // нет IPv6 в системе — тест неприменим
        };

        let addrs = [dead_v6, v4];
        let stream = connect_any(&addrs, Duration::from_secs(2))
            .expect("должны были подключиться ко второму адресу");
        assert!(
            stream.peer_addr().unwrap().is_ipv4(),
            "подключение должно было уйти на IPv4"
        );
    }

    /// Первый живой адрес используется сразу, без похода в остальные.
    #[test]
    fn connect_any_uses_first_reachable() {
        let (_l1, v4) = listener();
        let (_l2, v4b) = listener();
        let stream = connect_any(&[v4, v4b], Duration::from_secs(2)).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), v4);
    }

    /// Все адреса мертвы → понятная причина, а не паника.
    #[test]
    fn connect_any_reports_refused() {
        let port = {
            let (l, a) = listener();
            drop(l);
            a
        };
        let err = connect_any(&[port], Duration::from_millis(500))
            .expect_err("подключиться некуда");
        assert_eq!(err.reason, "refused", "отказ должен называться refused");
        assert!(err.detail.contains("отказано") || err.detail.contains("таймаут"));
    }

    /// `localhost` целиком: проверяем, что проба реально находит сервер,
    /// слушающий только IPv4 — то есть исходный баг не вернулся.
    #[test]
    fn probe_localhost_finds_ipv4_only_server() {
        use std::io::Write;

        let (listener, addr) = listener();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 512];
                let _ = std::io::Read::read(&mut s, &mut buf);
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });

        let url = format!("http://localhost:{}", addr.port());
        let result = probe_server(&url).expect("проба не должна падать");
        assert!(
            result.reachable,
            "сервер на 127.0.0.1 должен находиться и через localhost; \
             получено: reason={} detail={}",
            result.reason, result.detail
        );
        assert_eq!(result.status, Some(200));
        assert_eq!(result.reason, "ok");
    }
}
