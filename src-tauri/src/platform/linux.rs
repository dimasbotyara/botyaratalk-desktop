//! Обход самоподписанного сертификата в WebKitGTK.
//!
//! Tauri не даёт публичного «игнорируй ошибки TLS» — ни в конфиге, ни в
//! билдере окна. Зато `with_webview` отдаёт нативный `WebKitWebView`, а у
//! него есть ровно то, что нужно:
//!
//! 1. `webkit_web_context_set_tls_errors_policy(IGNORE)` — глобальная
//!    политика для процесса WebView;
//! 2. сигнал `load-failed-with-tls-errors` — точечно разрешает сертификат
//!    для конкретного хоста через `allow_tls_certificate_for_host`.
//!
//! Включаем оба: первый делает поведение предсказуемым для LAN, второй —
//! страховка на случай, если политика будет перезаписана движком.
//!
//! ## Как это связано с «Secure Context»
//!
//! `getUserMedia` доступен только в безопасном контексте: `https://…` или
//! `http://localhost`. По `http://192.168.x.x` WebView честно откажет.
//! Поэтому сервер botyaratalk и поднимает HTTPS с самоподписанным сертом
//! (`app/tls.py` в веб-репозитории) — а мы здесь лишь перестаём ругаться на
//! сам факт самоподписи. Схема остаётся `https`, значит и WebRTC работает.

use tauri::WebviewWindow;

use webkit2gtk::{SettingsExt, TLSErrorsPolicy, WebContextExt, WebViewExt};

/// Повесить политику на WebView главного окна. Вызывается из `setup`
/// после создания окна.
pub fn install_self_signed_tls_policy(window: &WebviewWindow, server: &str) {
    if !server.starts_with("https://") {
        log::info!("сервер по HTTP — TLS-политика не нужна");
        return;
    }

    let server_host = url::Url::parse(server)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string));

    let window = window.clone();
    if let Err(error) = window.with_webview(move |webview| {
        let webview = webview.inner();

        if let Some(context) = webview.context() {
            // В WebKitGTK 2.32+ метод помечен deprecated (политику предлагают
            // задавать через WebsiteDataManager), но работает и остаётся самым
            // коротким способом сказать «не проверяй сертификаты».
            #[allow(deprecated)]
            context.set_tls_errors_policy(TLSErrorsPolicy::Ignore);
            log::info!("WebKitGTK: TLS-политика Ignore установлена");
        }

        let host_for_signal = server_host.clone();
        webview.connect_load_failed_with_tls_errors(move |view, failing_uri, certificate, _errors| {
            // Сигнал приходит, когда загрузка упала именно на сертификате.
            // Разрешаем хост один раз — WebKit запомнит решение для сессии.
            let host = url::Url::parse(failing_uri)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))
                .or_else(|| host_for_signal.clone());

            let Some(host) = host else {
                return false;
            };

            if let Some(context) = view.context() {
                // Сигнатура: (сертификат, хост). Сертификат приходит прямо
                // из сигнала — ровно его WebKit и предлагает запомнить.
                context.allow_tls_certificate_for_host(certificate, &host);
                log::warn!("самоподписанный сертификат «{host}» принят (LAN-сервер)");
                view.reload();
            }
            true
        });
    }) {
        log::error!("не удалось включить TLS-обход: {error}");
    }
}


/// Включить медиастек WebKitGTK. **Без этого голоса не будет вообще.**
///
/// `WebKitSettings.enable-webrtc` по умолчанию `FALSE`, и при нём в окне
/// просто нет `RTCPeerConnection` — `voice.js` падает на первой же строке
/// создания соединения, а `getUserMedia` при этом прекрасно работает
/// (поэтому баг выглядит как «камера видна, но поговорить нельзя»).
/// Tauri этого флага не выставляет, так что включаем сами через
/// `with_webview` → нативный `WebKitWebView`.
///
/// Заодно:
/// * `enable-mediastream` — объекты `MediaStream`/`MediaStreamTrack`
///   (для голоса нужны оба, а не только устройства ввода);
/// * `enable-encrypted-media` — EME, нужен для некоторых DRM-путей и
///   безвреден здесь;
/// * видео ускоряем: WebRTC гоняет декодирование через GStreamer, и без
///   аппаратного ускорения звонок «на троих» съедает все ядра.
pub fn install_media_settings(window: &WebviewWindow) {
    let window = window.clone();
    if let Err(error) = window.with_webview(|webview| {
        let webview = webview.inner();
        let Some(settings) = WebViewExt::settings(&webview) else {
            log::error!("WebKitGTK: не удалось получить настройки WebView");
            return;
        };

        settings.set_enable_webrtc(true);
        settings.set_enable_media_stream(true);
        settings.set_enable_encrypted_media(true);
        // Разрешаем автовоспроизведение удалённого звука: без этого
        // входящий голос стартует только после клика по странице —
        // в звонке это выглядит как «собеседника не слышно».
        settings.set_media_playback_requires_user_gesture(false);
        settings.set_media_playback_allows_inline(true);

        // ВАЖНО: `enables_webrtc()` возвращает то, что мы сами записали, а не
        // факт наличия WebRTC в сборке. Единственная правда — `typeof
        // RTCPeerConnection` в JS, поэтому здесь только фиксируем намерение.
        crate::state::WEBRTC_SETTING.store(true, std::sync::atomic::Ordering::Relaxed);
        log::info!(
            "WebKitGTK {}: enable-webrtc выставлен, MediaStream={} (наличие WebRTC проверит JS)",
            webkit_version_string(),
            settings.enables_media_stream()
        );
    }) {
        log::error!("не удалось включить WebRTC в WebView: {error}");
    }
}

/// JS-прогрев доступа к микрофону — запускается на странице после загрузки.
///
/// ## Зачем это нужно
///
/// В WebKitGTK `navigator.mediaDevices.enumerateDevices()` **до первого
/// разрешённого `getUserMedia`** возвращает пустышки: устройства есть, но без
/// имён и идентификаторов (`label: ""`, `deviceId: ""`), а устройств вывода
/// (`audiooutput`) — ни одного. Проверено на WebKitGTK 2.54.2: до разрешения
/// список пустой по сути, после — полноценный, с настоящими именами
/// микрофонов. Chromium в той же ситуации отдаёт устройства сразу, поэтому
/// веб-версия в браузере список показывает, а в клиенте — нет.
///
/// Разрешение у нас уже автоматическое (`on_permission_request` → Allow),
/// но запрос должен кто-то сделать. Ждать первого входа в голосовой канал
/// нельзя: пользователь сначала открывает настройки и смотрит список. Поэтому
/// шелл делает это сам: тихо запрашивает аудио-дорожку, тут же её
/// освобождает и рассылает `devicechange`, чтобы уже открытый UI
/// перечитал список. Смотрите в логе: `медиа-прогрев`.
pub const MEDIA_WARMUP_JS: &str = r#"
(function () {
  const media = navigator.mediaDevices;
  if (!media || typeof media.getUserMedia !== 'function') return;
  media.getUserMedia({ audio: true })
    .then(function (stream) {
      stream.getTracks().forEach(function (track) { track.stop(); });
      // Список устройств мог уже отрисоваться пустым — даём странице
      // шанс перечитать его стандартным путём (listener на `devicechange`).
      try { media.dispatchEvent(new Event('devicechange')); } catch (_) {}
      console.info('[botyaratalk] медиа-прогрев: устройства перечислены');
    })
    .catch(function (error) {
      console.warn('[botyaratalk] медиа-прогрев не удался:', error);
    });
})();
"#;

/// Версия WebKitGTK, с которой слинкован бинарь.
#[cfg(target_os = "linux")]
pub fn webkit_version_string() -> String {
    // В крейте `webkit2gtk` этих геттеров нет — зовём C-API напрямую.
    unsafe {
        format!(
            "{}.{}.{}",
            webkit2gtk::ffi::webkit_get_major_version(),
            webkit2gtk::ffi::webkit_get_minor_version(),
            webkit2gtk::ffi::webkit_get_micro_version()
        )
    }
}

/// Синхронно дождаться, пока `install_media_settings`/`install_self_signed_tls_policy`
/// реально применятся в нативном WebView.
///
/// Почему это нужно: `with_webview` — асинхронный вызов (внутри —
/// `dispatch` в цикл событий GTK). Навигация, запущенная сразу после него,
/// успевает запросить страницу раньше политики TLS, и WebKit показывает
/// «Unacceptable TLS certificate». Сигнал готовности — запись флага из
/// самого колбэка `with_webview`.
pub fn wait_webkit_settings(window: &WebviewWindow) {
    use std::sync::mpsc;
    use std::time::Duration;

    let (tx, rx) = mpsc::channel::<()>();
    let window = window.clone();
    if window
        .with_webview(move |_| {
            let _ = tx.send(());
        })
        .is_err()
    {
        log::warn!("WebKitGTK: не удалось подтвердить готовность настроек");
        return;
    }

    // 2 секунды — заведомо больше, чем нужно главному потоку GTK, но не
    // настолько, чтобы «зависнуть» на сломанном окружении.
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(()) => log::debug!("WebKitGTK: настройки применились"),
        Err(_) => log::warn!("WebKitGTK: настройки не подтвердились за 2 с, грузим как есть"),
    }
}

// --------------------------------------------------------------- GBM / GPU

/// Починить «белое окно» на некоторых связках драйверов и WebKitGTK.
///
/// Симптом: окно открывается, но внутри пусто, а в консоли
/// `Failed to create GBM buffer of size 920x620: Недопустимый аргумент`.
/// WebKitGTK пытается отрисовать страницу через DMA-BUF/GBM (zero-copy
/// путь через GPU), а драйвер этот формат не отдаёт — рендерер падает,
/// и в окне остаётся пустота. С `WEBKIT_DISABLE_DMABUF_RENDERER=1`
/// WebKit переключается на программную растеризацию, и всё рисуется.
///
/// Кого это задевает: проприетарные NVIDIA-драйверы (особенно Wayland и
/// ноутбуки с Optimus), старые iGPU, некоторые VM. На чистом Mesa/AMD/Intel
/// путь работает, и трогать его незачем — поэтому по умолчанию выключено.
///
/// ВАЖНО: вызывать до создания первого WebView — WebKit читает переменную
/// при инициализации, позже она не действует. Поэтому это делает `run()`,
/// а не настройки окна.
///
/// Безопасность: `std::env::set_var` в Rust 2024 стал `unsafe` (в
/// многопоточном процессе менять окружение небезопасно). Мы вызываем его
/// самым первым делом, до старта GTK и потоков WebKit, когда гонки быть не
/// может. Edition проекта — 2021, поэтому вызов пока безопасный.
pub fn configure_graphics_from_env() {
    use std::env;

    // Явный выбор пользователя всегда главнее: если он уже выставил любую
    // из этих переменных — не спорим и ничего не переопределяем.
    for key in [
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
        "LIBGL_ALWAYS_SOFTWARE",
    ] {
        if env::var_os(key).is_some() {
            log::info!("графика: {key} задана пользователем, не трогаю");
            return;
        }
    }

    let config = crate::config::ConfigStore::load_before_start();
    if !config.disable_dmabuf_renderer {
        return;
    }

    env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    log::info!(
        "графика: WebKitGTK переключён на программный рендеринг \
         (WEBKIT_DISABLE_DMABUF_RENDERER=1, из config.json)"
    );
}
