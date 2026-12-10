//! Окна приложения: экран настройки (локальный) и главное окно (Remote URL).
//!
//! Здесь же живёт самый неочевидный кусок — выдача IPC-прав удалённой
//! странице. ACL в Tauri 2 статичен и привязан к origin'у, а адрес сервера
//! пользователь задаёт уже после сборки. Поэтому при каждом старте (и при
//! смене сервера из трея) мы добавляем capability в рантайме
//! (`AppHandle::add_capability`) — с точным origin'ом сервера и только теми
//! командами, которые нужны вебу.

use tauri::ipc::CapabilityBuilder;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::config::AppConfig;
use crate::error::AppError;
use crate::state::AppState;

pub const MAIN_WINDOW: &str = "main";
pub const SETUP_WINDOW: &str = "setup";

/// Команды, доступные удалённой странице. Больше — ни-ни: `setup_*`
/// (доступ к конфигу и файловой системе) сюда не входят сознательно.
const REMOTE_PERMISSIONS: &[&str] = &[
    "core:event:default",
    "allow-mic-state",
    "allow-mic-state-sync",
    "allow-notify",
    "allow-notification-support",
    "allow-app-info",
    "allow-open-external",
    "allow-webrtc-report",
    "allow-audio-inputs",
    "allow-set-default-audio-input",
];

// ------------------------------------------------------------ главное окно

/// Открыть (или пересоздать) главное окно с UI сервера.
///
/// `lang` — язык, выбранный на экране настройки. Он уезжает в cookie
/// `botyaratalk_lang`, которую читает `app/i18n.py` веб-версии, поэтому
/// страница приходит уже переведённой (и переключатель в настройках
/// мессенджера показывает тот же язык).
pub fn open_main_window(app: &AppHandle, server: &str, lang: &str) -> Result<(), AppError> {
    grant_remote_capability(app, server)?;

    // Один и тот же путь для «открыть» и «перезагрузить»: строку сервера
    // разбирает только `AppConfig::app_url`, а не каждый вызывающий.
    let target = AppConfig::new(server.to_string()).app_url("")?;

    // Если окно уже есть (смена сервера) — просто перезагружаем его на новый адрес.
    if let Some(existing) = app.get_webview_window(MAIN_WINDOW) {
        set_language_cookie(&existing, server, lang);
        existing
            .navigate(target.clone())
            .map_err(|e| AppError::System(e.to_string()))?;
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let url = target.to_string();
    // Окно открываем на пустой странице и уходим на сервер только после
    // того, как применятся нативные настройки WebView (TLS-политика без них
    // не срабатывает — см. `platform::wait_ready`). Иначе первый заход на
    // HTTPS-сервер упирается в «Unacceptable TLS certificate».
    let builder = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::App("about:blank".into()))
        .title("botyaratalk")
        .inner_size(1280.0, 820.0)
        .min_inner_size(720.0, 520.0)
        .center();

    // Своя кнопка закрытия у Tauri всё равно есть, а веб рисует свой заголовок —
    // оставляем системные рамки: так окно ведёт себя привычно в любом DE.
    let builder = platform_webview_tweaks(builder);
    let window = builder
        .build()
        .map_err(|e| AppError::System(format!("не удалось открыть окно: {e}")))?;

    set_language_cookie(&window, server, lang);

    // Хуки ставим здесь, а не в `lib::start_main`: окно создаётся двумя
    // путями (обычный старт и первый запуск через экран настройки), и второй
    // раньше оставался без TLS-обхода и медиа-настроек — то есть после
    // настройки сервера голос не работал бы, хотя всё «выглядит» рабочим.
    platform_hooks(app, &window, server);

    // Только теперь — на сервер. `wait_ready` блокирует главный поток до
    // применения настроек (обычно единицы миллисекунд).
    crate::platform::wait_ready(&window);
    window
        .navigate(target.clone())
        .map_err(|e| AppError::System(format!("не удалось открыть {url}: {e}")))?;

    if let Some(state) = app.try_state::<AppState>() {
        *state.main_window.lock().expect("poisoned") = Some(window.clone());
    }

    log::info!("главное окно открыто: {url}");
    Ok(())
}

/// Что делать, если сервер не загрузился.
///
/// Без этого окно показывает голое «Could not connect to localhost: Connection
/// refused» — и это тупик: в приложении нет адресной строки, а `Ctrl+R`
/// перезагружает ту же самую ошибку. Пользователь не может ни исправить
/// адрес, ни вернуться к настройке.
///
/// Поэтому при ошибке загрузки открываем **локальный** экран настройки: он
/// всегда доступен, показывает причину и текущий адрес, и из него можно
/// исправить порт и переподключиться.
#[cfg(target_os = "linux")]
pub fn attach_load_failure_handler(window: &WebviewWindow, app: &AppHandle) {
    use webkit2gtk::WebViewExt;

    let app_handle = app.clone();

    let _ = window.with_webview(move |webview| {
        let view = webview.inner();
        view.connect_load_failed(move |_, _event, uri, error| {
            // Ошибки отмены (пользователь ушёл со страницы) — не наш случай.
            let message = error.message().to_string();
            if message.contains("cancelled") || message.contains("Cancelled") {
                return false;
            }

            log::warn!("страница не загрузилась: {uri} — {message}");

            // Запоминаем причину, чтобы экран настройки её показал.
            if let Some(state) = app_handle.try_state::<AppState>() {
                *state.startup_error.lock().expect("poisoned") =
                    Some(format!("{uri} — {message}"));
            }

            let app_for_task = app_handle.clone();
            let _ = app_handle.run_on_main_thread(move || {
                if let Err(error) = open_setup_window(&app_for_task) {
                    log::error!("не удалось открыть экран настройки: {error}");
                    return;
                }
                // Главное окно с ошибкой больше не нужно: оставлять его
                // рядом — значит показывать пользователю два окна, одно из
                // которых заведомо бесполезно. Ищем по имени: колбэк `Fn`
                // вызывается многократно, поэтому захваченное значение
                // перемещать (`move`) нельзя.
                if let Some(main) = app_for_task.get_webview_window(MAIN_WINDOW) {
                    main.hide().ok();
                }
            });
            false
        });
    });
}

/// На Windows/macOS WebView2/WKWebView используют другой API для перехвата
/// ошибок навигации. Пока оставляем нативную страницу ошибки WebView:
/// пользователь может сменить сервер из трея/меню.
#[cfg(not(target_os = "linux"))]
pub fn attach_load_failure_handler(_window: &WebviewWindow, _app: &AppHandle) {}

/// Всё, что нужно живому WebView: закрытие в трей, обход самоподписанного
/// сертификата и включение медиастека.
fn platform_hooks(app: &AppHandle, window: &WebviewWindow, server: &str) {
    attach_close_handler(window, app);
    crate::platform::install_self_signed_tls_policy(window, server);
    // Голос/камера/шаринг: WebKitGTK по умолчанию не включает WebRTC.
    crate::platform::install_media_settings(window);
    // Не смогли загрузить сервер — покажем настройку, а не мёртвое окно.
    attach_load_failure_handler(window, app);
}

/// Положить в cookie-хранилище WebView `botyaratalk_lang=<lang>`.
///
/// Cookie ставим от имени сервера (домен = хост сервера), а не от
/// `tauri://localhost`, иначе браузерный движок её не отдаст странице.
/// Ошибку не пробрасываем: язык — украшение, из-за него окно не должно
/// не открыться. Веб сам выберет язык по `Accept-Language`, если cookie нет.
fn set_language_cookie(window: &WebviewWindow, server: &str, lang: &str) {
    use tauri::webview::cookie::{Cookie, CookieBuilder};

    let config = AppConfig::new(server.to_string());
    if config.server.is_empty() {
        return;
    }
    let host = config.host();
    let is_https = config.server.starts_with("https://");

    let cookie: Cookie<'static> = CookieBuilder::new("botyaratalk_lang", lang.to_string())
        .domain(host)
        .path("/")
        .secure(is_https)
        .http_only(false) // её читает и JS веб-версии (`storage`/i18n)
        .build();

    if let Err(error) = window.set_cookie(cookie) {
        log::warn!("не удалось поставить cookie языка «{lang}»: {error}");
    } else {
        log::info!("язык интерфейса: {lang}");
    }
}

/// Свернуть/показать/сфокусировать главное окно — общая точка для трея и
/// клика по уведомлению.
pub fn focus_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        // Окна ещё нет (пользователь в настройке) — открываем.
        if let Some(config) = app
            .try_state::<AppState>()
            .and_then(|state| state.config())
        {
            if open_main_window(app, &config.server, &config.lang).is_err() {
                let _ = open_setup_window(app);
            }
        } else {
            let _ = open_setup_window(app);
        }
        return;
    };
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    let _ = window.show();
    let _ = window.set_focus();
}

// ----------------------------------------------------------- окно настройки

/// Открыть экран первичной настройки (локальный HTML из бандла).
pub fn open_setup_window(app: &AppHandle) -> Result<WebviewWindow, AppError> {
    if let Some(existing) = app.get_webview_window(SETUP_WINDOW) {
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(existing);
    }

    let window = WebviewWindowBuilder::new(app, SETUP_WINDOW, WebviewUrl::App("setup.html".into()))
        .title("botyaratalk — подключение к серверу")
        .inner_size(920.0, 620.0)
        .min_inner_size(640.0, 520.0)
        .center()
        .resizable(true)
        .build()
        .map_err(|e| AppError::System(format!("не удалось открыть экран настройки: {e}")))?;

    if let Some(state) = app.try_state::<AppState>() {
        *state.setup_window.lock().expect("poisoned") = Some(window.clone());
    }
    Ok(window)
}

// ------------------------------------------------------------------- ACL

/// Выдать главному окну право вызывать команды с конкретного origin'а.
///
/// `add_capability` доступен благодаря фиче `dynamic-acl` (включена в tauri
/// по умолчанию). Строка парсится как JSON-описание capability — формат тот
/// же, что у файлов в `capabilities/`.
///
/// Важно: `remote.urls` использует URLPattern, поэтому origin без пути
/// (`https://192.168.1.42:14098`) покрывает все страницы сервера.
pub fn grant_remote_capability(app: &AppHandle, server: &str) -> Result<(), AppError> {
    let mut capability = CapabilityBuilder::new("main-remote")
        // Выданный capability сам по себе не привязан к локальному origin'у;
        // ограничиваем удалённым адресом и меткой окна.
        .local(false)
        .remote(server.to_string())
        .window(MAIN_WINDOW);
    // У билдера только `permission()` — по одному; набора (`permissions`) нет.
    for permission in REMOTE_PERMISSIONS {
        capability = capability.permission(*permission);
    }

    app.add_capability(capability)
        .map_err(|e| AppError::System(format!("не удалось выдать IPC-права для {server}: {e}")))?;
    log::info!("IPC-права для origin «{server}» выданы");
    Ok(())
}

// ------------------------------------------------------- платформенные штрихи

/// Общие для всех ОС доработки WebView: разрешения на камеру/микрофон,
/// дополнительные флаги движка и обработка закрытия окна.
fn platform_webview_tweaks<'a, R: tauri::Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    // Разрешаем камеру, микрофон, уведомления и буфер обмена без диалога ОС:
    // доверие уже выражено тем, что пользователь сам вписал адрес сервера.
    let builder = builder.on_permission_request(|_webview, kind| {
        use tauri::webview::{PermissionKind, PermissionResponse};
        match kind {
            PermissionKind::Microphone
            | PermissionKind::Camera
            | PermissionKind::Notifications
            | PermissionKind::ClipboardRead
            // Демонстрация экрана: на Linux WebKitGTK приходит сюда как
            // DisplayCapture и без явного Allow `getDisplayMedia()` сразу
            // отклоняется — без системного диалога выбора окна.
            // На Windows/macOS это же право нужно WebView2/WKWebView.
            | PermissionKind::DisplayCapture => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        }
    });

    // Linux: WebKitGTK показывает устройства (список микрофонов и т.п.)
    // только после первого разрешённого `getUserMedia` — см. комментарий
    // к `MEDIA_WARMUP_JS`. Разрешение у нас автоматическое, поэтому после
    // загрузки страницы тихо делаем запрос от её имени.
    #[cfg(target_os = "linux")]
    let builder = builder.on_page_load(|webview, payload| {
        use tauri::webview::PageLoadEvent;

        // Прогрев нужен только реальным страницам сервера: `about:blank`,
        // на котором окно ждёт применения настроек, не считаем.
        if payload.event() != PageLoadEvent::Finished || payload.url().as_str() == "about:blank" {
            return;
        }
        let js = crate::platform::MEDIA_WARMUP_JS;
        if let Err(error) = webview.eval(js.to_string()) {
            log::warn!("медиа-прогрев не запущен: {error}");
        } else {
            log::debug!("медиа-прогрев запущен на {}", payload.url());
        }
    });

    // Electron-подобные «сторонние» окна (target=_blank) не открываем внутри
    // приложения: внешние ссылки должен открывать системный браузер.
    let builder = builder.on_new_window(|url: url::Url, _features: tauri::webview::NewWindowFeatures| {
        log::debug!("перехвачен target=_blank: {url}");
        tauri::webview::NewWindowResponse::<R>::Deny
    });

    #[cfg(target_os = "windows")]
    let builder = builder.additional_browser_args(
        // Разрешаем самоподписанный сертификат для локального сервера и
        // отключаем «умный экран» SmartScreen (он режет LAN-адреса).
        "--ignore-certificate-errors --disable-features=msSmartScreenProtection,msWebOOUI,msPdfOOUI",
    );

    builder
}

/// По умолчанию закрытие окна прячет его в трей, а не завершает приложение.
/// Выход — только через меню трея.
pub fn attach_close_handler(window: &WebviewWindow, app: &AppHandle) {
    let app_handle = app.clone();
    let window_clone = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            let close_to_tray = app_handle
                .try_state::<AppState>()
                .and_then(|state| state.config())
                .map(|config| config.close_to_tray)
                .unwrap_or(true);
            if close_to_tray {
                api.prevent_close();
                let _ = window_clone.hide();
            }
        }
    });
}

/// «Сменить сервер…» из трея: просим UI сохранить сессию, показываем настройку.
pub fn change_server(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = tauri::Emitter::emit(&window, crate::events::SERVER_CHANGING, ());
        let _ = window.hide();
    }
    if let Err(error) = open_setup_window(app) {
        log::error!("не удалось открыть экран настройки: {error}");
    }
}
