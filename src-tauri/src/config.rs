//! Адрес сервера: валидация, нормализация, хранение в `app_config_dir`.
//!
//! Файл `config.json` — единственное место, где живёт настройка. Раскладка:
//!
//! ```json
//! {
//!   "server": "https://192.168.1.42:14098",
//!   "allow_invalid_certificates": true,
//!   "shortcut": "Ctrl+Shift+M",
//!   "close_to_tray": true,
//!   "lang": "ru",
//!   "saved_at": 1730612345
//! }
//! ```
//!
//! Почему не `tauri-plugin-store`: у нас одно поле и жёсткие требования к
//! поведению при битом файле (не падать, а вернуть `None` и показать экран
//! настройки). Своя структура с `#[serde(default)]` даёт ещё и прямую
//! совместимость «старый конфиг + новые поля».

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::AppError;

/// Порт по умолчанию: подставляется к адресам без порта.
///
/// История: до 0.2.0 дефолтом был `5000` — сервер переехал на `14098`
/// (см. [`LEGACY_DEFAULT_PORT`] и миграцию в `ConfigStore::load`).
pub const DEFAULT_PORT: u16 = 14098;

/// Старый порт по умолчанию (сборки до 0.2.0).
///
/// Нужен только миграции: конфиги, записанные прошлыми сборками, хранят
/// `default_port: 5000` и адрес вида `https://host:5000` — не потому, что
/// пользователь так выбрал, а потому что это был вшитый дефолт. Значение
/// из конфига сильнее константы, поэтому без миграции смена
/// [`DEFAULT_PORT`] не действовала бы вообще (на этом и посыпались).
/// Оба места переписываются на новый дефолт при первом запуске.
pub const LEGACY_DEFAULT_PORT: u16 = 5000;

/// Конфигурация приложения целиком (файл целиком).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Нормализованный базовый URL: `https://host:port`, без пути и слэша.
    pub server: String,
    /// Разрешать самоподписанный сертификат при загрузке UI с сервера.
    #[serde(default = "default_true")]
    pub allow_invalid_certificates: bool,
    /// Глобальный хоткей переключения микрофона (синтаксис Tauri).
    #[serde(default = "default_shortcut")]
    pub shortcut: String,
    /// Сворачивать в трей вместо выхода при закрытии окна.
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// Порт, который подставляется, если в адресе его нет.
    ///
    /// Публичный, чтобы его можно было поменять **без перекомпиляции**: у
    /// пользователя может быть сервер на `14098`, и лезть в исходники ради
    /// этого — неправильно. `DEFAULT_PORT` остаётся значением по умолчанию.
    #[serde(default = "default_port", skip_serializing_if = "Option::is_none")]
    pub default_port: Option<u16>,
    /// Язык интерфейса, выбранный на экране настройки: `ru` или `en`.
    /// Прокидывается в WebView cookie `botyaratalk_lang`, поэтому сервер
    /// отдаёт страницу уже на нужном языке (см. `app/i18n.py` в вебе).
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Включить программный рендеринг WebKitGTK
    /// (`WEBKIT_DISABLE_DMABUF_RENDERER=1`).
    ///
    /// Нужно, когда окно открывается пустым, а в консоли
    /// `Failed to create GBM buffer ...`: значит драйвер не отдаёт DMA-BUF,
    /// и WebKit не может отрисовать страницу через GPU. Цена — чуть больше
    /// нагрузки на CPU и отсутствие аппаратного ускорения видео.
    #[serde(default = "default_true")]
    pub disable_dmabuf_renderer: bool,
    /// Unix-время сохранения — чисто информативно (экран настройки показывает).
    #[serde(default)]
    pub saved_at: u64,
}

fn default_true() -> bool {
    true
}

fn default_port() -> Option<u16> {
    Some(DEFAULT_PORT)
}

fn default_shortcut() -> String {
    "Ctrl+Shift+M".to_string()
}

pub fn default_lang() -> String {
    "ru".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl AppConfig {
    pub fn new(server: String) -> Self {
        Self {
            server,
            allow_invalid_certificates: true,
            shortcut: default_shortcut(),
            close_to_tray: true,
            default_port: Some(DEFAULT_PORT),
            lang: default_lang(),
            disable_dmabuf_renderer: true,
            saved_at: now_unix(),
        }
    }

    /// Порт для адресов без порта: из конфига, иначе `DEFAULT_PORT`.
    ///
    /// `0` — заведомо неверный порт, поэтому считаем это опечаткой и
    /// возвращаемся к стандартному значению.
    pub fn port(&self) -> u16 {
        match self.default_port {
            Some(port) if port > 0 => port,
            _ => DEFAULT_PORT,
        }
    }

    /// URL, который грузит WebView. Корневой путь — сервер сам редиректит
    /// на `/app`, `/auth` или `/onboarding` в зависимости от cookie-сессии.
    /// Используется окном и `server_retry`: единственное место, где строка
    /// конфига превращается в `Url`.
    pub fn app_url(&self, suffix: &str) -> Result<Url, AppError> {
        let base = self.server.trim_end_matches('/');
        Url::parse(&format!("{base}/{suffix}"))
            .map_err(|e| AppError::Config(format!("не удалось разобрать сохранённый URL: {e}")))
    }

    /// Хост без порта — для cookie языка и сообщений в логе.
    pub fn host(&self) -> String {
        Url::parse(&self.server)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| "localhost".to_string())
    }
}

/// Приводит язык из UI к двум поддерживаемым: `ru` и `en`.
/// Всё незнакомое — `ru` (основная аудитория проекта), `en-*` — `en`.
pub fn normalize_lang(input: &str) -> String {
    match input.trim().to_lowercase().split(['-', '_']).next() {
        Some("en") => "en".to_string(),
        _ => "ru".to_string(),
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Работа с файлом конфигурации в `app_config_dir`.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(app_config_dir: &Path) -> Self {
        Self {
            path: app_config_dir.join("config.json"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Прочитать конфиг **до** старта Tauri.
    ///
    /// Нужно ровно для одного: узнать, надо ли выставить переменные окружения
    /// графики. WebKit читает их один раз, при инициализации, — то есть
    /// раньше, чем Tauri вообще создаст приложение и отдаст `app_config_dir`.
    /// Поэтому путь строим сами, тем же способом, что и Tauri (`$XDG_CONFIG_HOME`
    /// → `~/.config` → имя приложения из `tauri.conf.json`).
    ///
    /// Любая проблема — тихий дефолт: хуже, чем «нет настройки», стать не может.
    pub fn load_before_start() -> AppConfig {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
            });

        let Some(dir) = dir else {
            return AppConfig::default();
        };

        ConfigStore::new(&dir.join("chat.botyaratalk.desktop"))
            .load()
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Читает конфиг. Любая проблема (нет файла, битый JSON, пустой адрес)
    /// даёт `Ok(None)` — приложение просто покажет экран настройки.
    /// Настоящие ошибки ввода-вывода (нет прав) — `Err`, чтобы их было видно.
    pub fn load(&self) -> Result<Option<AppConfig>, AppError> {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(AppError::Config(err.to_string())),
        };

        match serde_json::from_str::<AppConfig>(&raw) {
            Ok(mut config) if !config.server.trim().is_empty() => {
                // Порт из адреса (если указан) — решающий аргумент миграции:
                // он говорит, куда пользователь реально ходит.
                let server_port = url::Url::parse(&config.server)
                    .ok()
                    .and_then(|url| url.port());

                // Ловушка №1: `default_port` в конфиге сильнее константы
                // [`DEFAULT_PORT`], а записан он был не выбором пользователя,
                // а прошлой сборкой (`AppConfig::new` всегда сохраняет
                // значение на тот момент). Хранимый старый дефолт навсегда
                // побеждал бы новый — сбрасываем его и сохраняем.
                //
                // Исключение — адрес с явным легаси-портом: так выглядит
                // осознанное «мой сервер остался на 5000», и такое право
                // пользователя не оспариваем (см. `migrate_default_port`).
                if config.default_port == Some(LEGACY_DEFAULT_PORT)
                    && server_port != Some(LEGACY_DEFAULT_PORT)
                {
                    log::info!(
                        "конфиг: default_port {} — старый дефолт, переношу на {DEFAULT_PORT}",
                        config.default_port.unwrap()
                    );
                    config.default_port = None; // `port()` вернёт новый DEFAULT_PORT
                    let _ = self.save(&config);
                }

                // Ловушка №2: порт в адресе — это ещё и прежний дефолт.
                // `https://host:5000` в конфиге почти наверняка означает
                // «когда-то подставилось само», а не «пользователь выбрал»:
                // переносим на актуальный порт.
                if let Some(migrated) = migrate_default_port(&config) {
                    log::info!("конфиг: порт по умолчанию изменился, адрес {server_before} → {migrated}", server_before = config.server);
                    config.server = migrated;
                    // Сохраняем сразу: иначе миграция будет повторяться.
                    let _ = self.save(&config);
                }
                Ok(Some(config))
            }
            Ok(_) => Ok(None),
            Err(err) => {
                // Битый файл не должен блокировать запуск: переименовываем в
                // .broken и стартуем как в первый раз.
                log::warn!("config.json не читается ({err}), сохраняю как config.json.broken");
                let _ = fs::rename(&self.path, self.path.with_extension("json.broken"));
                Ok(None)
            }
        }
    }

    /// Атомарная запись: сначала временный файл, потом rename.
    /// Иначе выключение питания в момент записи оставит обрезанный JSON.
    pub fn save(&self, config: &AppConfig) -> Result<(), AppError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(config)
            .map_err(|e| AppError::Config(e.to_string()))?;

        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json.as_bytes())?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Переписать `server`, если в нём зашит старый порт по умолчанию.
///
/// Условие срабатывания — оба пункта:
///   1. в `server` порт указан **явно**;
///   2. этот порт совпадает с [`LEGACY_DEFAULT_PORT`] — то есть когда-то он
///      был вшитым дефолтом и подставился сам, а не был выбран вручную.
///
/// Так `https://host:5000` из старого конфига переезжает на актуальный порт,
/// но адрес, который пользователь написал руками (`https://host:9000`),
/// остаётся неприкосновенным.
fn migrate_default_port(config: &AppConfig) -> Option<String> {
    let wanted = config.port();
    if wanted == LEGACY_DEFAULT_PORT {
        return None;
    }

    let url = url::Url::parse(&config.server).ok()?;
    let explicit = url.port()?; // порт не указан — подставится новый сам
    if explicit != LEGACY_DEFAULT_PORT {
        return None; // человек указал свой порт осознанно
    }

    let host = url.host_str()?;
    let host_part = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    Some(format!("{}://{}:{}", url.scheme(), host_part, wanted))
}

/// Разбор того, что пользователь ввёл в поле «адрес сервера».
///
/// Принимаем максимально широкий набор форм, потому что вводить это будут
/// руками с телефона/стикера:
///
/// | ввод                      | результат                     |
/// |---------------------------|-------------------------------|
/// | `192.168.1.42`            | `https://192.168.1.42:14098`  |
/// | `192.168.1.42:8080`       | `https://192.168.1.42:8080`   |
/// | `http://192.168.1.42`     | `http://192.168.1.42:14098`   |
/// | `https://my-server.local` | `https://my-server.local:14098`|
/// | `https://host/`           | `https://host:14098` (путь режем) |
/// | `пример.рф`               | ошибка: только ASCII-хосты    |
pub fn normalize_server(input: &str) -> Result<String, AppError> {
    normalize_server_with_port(input, DEFAULT_PORT)
}

/// То же, но с настраиваемым портом по умолчанию (см. `AppConfig::port`).
pub fn normalize_server_with_port(input: &str, default_port: u16) -> Result<String, AppError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidAddress("пустой адрес".into()));
    }

    // `url` молча превращает «пример.рф» в punycode (`xn--e1afmkfd.xn--p1ai`),
    // и пользователь увидел бы в конфиге строку, которую не вводил. Сервер
    // живёт в LAN, где кириллических доменов не бывает, — отклоняем с
    // подсказкой вместо загадочной подмены.
    if !trimmed.is_ascii() {
        return Err(AppError::InvalidAddress(
            "адрес должен быть ASCII: введите IP (например 192.168.1.42) \
             или латинское имя хоста"
                .into(),
        ));
    }

    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };

    let parsed = Url::parse(&with_scheme)
        .map_err(|_| AppError::InvalidAddress(trimmed.to_string()))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::InvalidAddress(format!(
                "поддерживаются только http и https, получено «{other}»"
            )))
        }
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::InvalidAddress(trimmed.to_string()))?;
    if host.is_empty() {
        return Err(AppError::InvalidAddress(trimmed.to_string()));
    }

    let port = parsed.port().unwrap_or(default_port);
    let host_part = if host.contains(':') && !host.starts_with('[') {
        // IPv6 без скобок из Url::host_str() не приходит, но подстрахуемся.
        format!("[{host}]")
    } else {
        host.to_string()
    };

    Ok(format!("{}://{}:{}", parsed.scheme(), host_part, port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn normalizes_bare_ip_with_default_port() {
        assert_eq!(
            normalize_server("192.168.1.42").unwrap(),
            "https://192.168.1.42:14098"
        );
    }

    #[test]
    fn keeps_explicit_port_and_scheme() {
        assert_eq!(
            normalize_server("http://10.0.0.7:8080").unwrap(),
            "http://10.0.0.7:8080"
        );
        assert_eq!(
            normalize_server("  https://mess.local:8443  ").unwrap(),
            "https://mess.local:8443"
        );
    }

    #[test]
    fn strips_path_and_trailing_slash() {
        assert_eq!(
            normalize_server("192.168.1.42:14098/").unwrap(),
            "https://192.168.1.42:14098"
        );
        assert_eq!(
            normalize_server("https://host/app/chat?x=1").unwrap(),
            "https://host:14098"
        );
    }

    #[test]
    fn rejects_empty_and_unknown_schemes() {
        assert!(normalize_server("").is_err());
        assert!(normalize_server("   ").is_err());
        assert!(normalize_server("ftp://host").is_err());
        assert!(normalize_server("javascript:alert(1)").is_err());
    }

    #[test]
    fn rejects_cyrillic_host() {
        // URL-парсер такое не примет без IDNA-обработки — и правильно:
        // сервер живёт в LAN, домена-кириллицы там не бывает.
        assert!(normalize_server("пример.рф").is_err());
    }

    #[test]
    fn roundtrip_config_file() {
        let dir = std::env::temp_dir().join(format!("botyaratalk-test-{}", now_unix()));
        let store = ConfigStore::new(&dir);
        assert!(store.load().unwrap().is_none());

        let server = normalize_server("127.0.0.1").unwrap();
        let config = AppConfig::new(server.clone());
        store.save(&config).unwrap();

        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.server, server);
        assert_eq!(loaded.shortcut, "Ctrl+Shift+M");
        assert!(loaded.allow_invalid_certificates);
        assert_eq!(loaded.app_url("").unwrap().as_str(), "https://127.0.0.1:14098/");
        // Порт и схема сохраняются, хвостовой слэш не задваивается.
        assert_eq!(loaded.host(), "127.0.0.1");

        fs::remove_dir_all(PathBuf::from(dir)).ok();
    }

    #[test]
    fn broken_file_returns_none_and_is_preserved() {
        let dir = std::env::temp_dir().join(format!("botyaratalk-broken-{}", now_unix()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::new(&dir);
        fs::write(store.path(), b"{ this is not json").unwrap();

        assert!(store.load().unwrap().is_none());
        assert!(dir.join("config.json.broken").exists(), "битый файл сохранён рядом");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_optional_fields_get_defaults() {
        let dir = std::env::temp_dir().join(format!("botyaratalk-partial-{}", now_unix()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::new(&dir);
        fs::write(store.path(), br#"{"server":"https://host:5000"}"#).unwrap();

        let config = store.load().unwrap().unwrap();
        assert!(config.allow_invalid_certificates);
        assert!(config.close_to_tray);
        assert_eq!(config.shortcut, "Ctrl+Shift+M");
        // Конфиг, записанный до появления выбора языка, не должен его терять.
        assert_eq!(config.lang, "ru");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn normalizes_language_tag() {
        assert_eq!(normalize_lang("ru"), "ru");
        assert_eq!(normalize_lang("RU"), "ru");
        assert_eq!(normalize_lang("ru-RU"), "ru");
        assert_eq!(normalize_lang("en"), "en");
        assert_eq!(normalize_lang("en-US"), "en");
        // Неизвестное и пустое — русский: основная аудитория проекта.
        assert_eq!(normalize_lang("de"), "ru");
        assert_eq!(normalize_lang(""), "ru");
    }

    #[test]
    fn dmabuf_default_on() {
        // По умолчанию обход включён: пустое окно — худший баг, чем
        // отсутствие аппаратного ускорения.
        let config: AppConfig = serde_json::from_str(r#"{"server":"https://example.org"}"#).unwrap();
        assert!(config.disable_dmabuf_renderer);
    }

    #[test]
    fn dmabuf_can_be_disabled() {
        let config: AppConfig = serde_json::from_str(
            r#"{"server":"https://example.org","disable_dmabuf_renderer":false}"#,
        )
        .unwrap();
        assert!(!config.disable_dmabuf_renderer);
    }

    // ------------------------------------------------ порт по умолчанию ≠ 5000

    #[test]
    fn explicit_custom_port_is_kept() {
        // Пользователь поменял порт на сервере — вводит его явно.
        assert_eq!(normalize_server("192.168.1.42:14098").unwrap(), "https://192.168.1.42:14098");
        assert_eq!(normalize_server("http://localhost:14098").unwrap(), "http://localhost:14098");
        assert_eq!(normalize_server("https://nas.local:14098/").unwrap(), "https://nas.local:14098");
    }

    #[test]
    fn bare_host_gets_default_port() {
        // Вот это и есть подвох: без порта подставляется константа.
        assert_eq!(normalize_server("192.168.1.42").unwrap(), "https://192.168.1.42:14098");
        assert_eq!(normalize_server("nas.local").unwrap(), "https://nas.local:14098");
    }

    // ------------------------------------------------ порт из конфига

    #[test]
    fn config_port_overrides_default() {
        // Пользователь поменял порт на сервере — и не хочет пересобирать.
        let config: AppConfig = serde_json::from_str(
            r#"{"server":"https://192.168.1.42:14098","default_port":14098}"#,
        )
        .unwrap();
        assert_eq!(config.port(), 14098);
        assert_eq!(
            normalize_server_with_port("192.168.1.42", config.port()).unwrap(),
            "https://192.168.1.42:14098"
        );
    }

    #[test]
    fn missing_port_field_falls_back_to_constant() {
        let config: AppConfig =
            serde_json::from_str(r#"{"server":"https://192.168.1.42"}"#).unwrap();
        assert_eq!(config.port(), DEFAULT_PORT);
    }

    #[test]
    fn zero_port_is_treated_as_typo() {
        // 0 — заведомо неверный порт: не даём приложению уйти в никуда.
        let config: AppConfig =
            serde_json::from_str(r#"{"server":"https://h","default_port":0}"#).unwrap();
        assert_eq!(config.port(), DEFAULT_PORT);
    }

    #[test]
    fn explicit_port_in_address_wins_over_config() {
        let config: AppConfig =
            serde_json::from_str(r#"{"server":"https://h:9000","default_port":14098}"#).unwrap();
        assert_eq!(
            normalize_server_with_port("h:9000", config.port()).unwrap(),
            "https://h:9000"
        );
    }

    #[test]
    fn migrates_old_default_port_to_new_one() {
        // Ровно случай пользователя: сервер переехал на 14098, адрес в
        // конфиге остался с прежним дефолтом.
        let config: AppConfig = serde_json::from_str(
            r#"{"server":"https://localhost:5000","default_port":14098}"#,
        )
        .unwrap();
        assert_eq!(
            migrate_default_port(&config).as_deref(),
            Some("https://localhost:14098")
        );
    }

    #[test]
    fn does_not_touch_explicitly_chosen_port() {
        let config: AppConfig = serde_json::from_str(
            r#"{"server":"https://nas.local:9000","default_port":14098}"#,
        )
        .unwrap();
        assert_eq!(migrate_default_port(&config), None);
    }

    #[test]
    fn does_not_migrate_when_port_absent_or_equal() {
        // Порта нет — подставится новый при нормализации.
        let a: AppConfig =
            serde_json::from_str(r#"{"server":"https://localhost","default_port":14098}"#).unwrap();
        assert_eq!(migrate_default_port(&a), None);

        // Порт совпадает с актуальным дефолтом — переносить нечего.
        let b: AppConfig =
            serde_json::from_str(r#"{"server":"https://localhost:14098"}"#).unwrap();
        assert_eq!(migrate_default_port(&b), None);
    }

    // ------------------------------------------------ миграция легаси-конфигов

    #[test]
    fn legacy_default_port_field_is_reset() {
        // Конфиг от сборки до 0.2.0: `default_port: 5000` записан не выбором
        // пользователя, а самой программой. Он сильнее новой константы, поэтому
        // без сброса смена DEFAULT_PORT не действовала бы (ровно это и было).
        let dir = std::env::temp_dir().join(format!("botyaratalk-legacy-port-{}", now_unix()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::new(&dir);
        fs::write(
            store.path(),
            br#"{"server":"https://192.168.1.42:14098","default_port":5000}"#,
        )
        .unwrap();

        let config = store.load().unwrap().unwrap();
        assert_eq!(config.port(), DEFAULT_PORT);
        assert_eq!(config.server, "https://192.168.1.42:14098", "адрес свой, не трогаем");

        // Поле переписано, чтобы миграция не повторялась.
        let raw = fs::read_to_string(store.path()).unwrap();
        assert!(!raw.contains("5000"), "легаси-порт должен исчезнуть из файла: {raw}");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn legacy_default_port_field_genuinely_set_to_legacy_stays() {
        // Осознанный «мой сервер остался на 5000»: адрес с явным :5000 плюс
        // `default_port: 5000` в конфиге. Миграция такое сочетание не трогает
        // ни в поле, ни в адресе — иначе выбор пользователя невозможно
        // было бы выразить вовсе.
        let dir = std::env::temp_dir().join(format!("botyaratalk-legacy-keep-{}", now_unix()));
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::new(&dir);
        fs::write(
            store.path(),
            br#"{"server":"https://nas.local:5000","default_port":5000}"#,
        )
        .unwrap();

        let config = store.load().unwrap().unwrap();
        assert_eq!(config.default_port, Some(LEGACY_DEFAULT_PORT));
        assert_eq!(config.server, "https://nas.local:5000");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn legacy_address_without_port_field_migrates() {
        // Конфиг старой сборки, где пользователь уже переехал: поле
        // `default_port` отсутствует (значит, действует новый DEFAULT_PORT),
        // а адрес всё ещё с вшитым когда-то :5000 — переносим адрес.
        let config: AppConfig =
            serde_json::from_str(r#"{"server":"https://localhost:5000"}"#).unwrap();
        assert_eq!(config.port(), DEFAULT_PORT);
        assert_eq!(
            migrate_default_port(&config).as_deref(),
            Some("https://localhost:14098")
        );
    }

    #[test]
    fn migration_keeps_host_and_scheme() {
        let config: AppConfig = serde_json::from_str(
            r#"{"server":"http://192.168.1.42:5000","default_port":14098}"#,
        )
        .unwrap();
        assert_eq!(
            migrate_default_port(&config).as_deref(),
            Some("http://192.168.1.42:14098")
        );
    }
}
