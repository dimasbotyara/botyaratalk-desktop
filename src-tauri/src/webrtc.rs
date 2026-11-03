//! Честная диагностика WebRTC.
//!
//! ## Проблема, которую решает этот модуль
//!
//! Дистрибутивы собирают WebKitGTK **без WebRTC**: в `Source/cmake/OptionsGTK.cmake`
//! `ENABLE_WEB_RTC` наследует `ENABLE_EXPERIMENTAL_FEATURES`, а он выключен.
//! Проверено на Debian 13 (2.54.0), Ubuntu 24.04/26.04 (2.52.6) и рантайме
//! Flathub GNOME 50 (2.54.1): `getUserMedia` есть, `RTCPeerConnection` — нет.
//!
//! Хуже того, настройка `enable-webrtc` **врёт**: это заглушка, которая просто
//! сохраняет присланное значение и читается обратно как `true` на сборке,
//! где за ней ничего нет. Поэтому «мы включили WebRTC и оно `true`» ничего
//! не доказывает — единственная правда живёт в JS: `typeof RTCPeerConnection`.
//!
//! Задача модуля — не «починить» (это невозможно из приложения), а назвать
//! причину: сообщение «голос не работает» бесполезно, а «в вашем WebKitGTK
//! нет WebRTC, вот два выхода» — полезно.

use serde::Serialize;

/// Что удалось узнать о медиастеке на нативной стороне.
#[derive(Debug, Clone, Serialize)]
pub struct WebRtcReport {
    pub platform: &'static str,
    /// Настройка WebKitGTK `enable-webrtc` после нашего включения.
    /// `true` ничего не гарантирует — см. комментарий к модулю.
    pub setting_enabled: bool,
    /// Версия WebKitGTK (`2.54.0`) или `None` вне Linux.
    pub webkit_version: Option<String>,
    /// Найден ли `libgstwebrtc.so` — GStreamer-бэкенд WebRTC.
    pub gst_webrtc_present: bool,
    /// Найден ли `libgstnice.so` — ICE-стек; без него соединение не встанет.
    pub gst_nice_present: bool,
    /// Что делать пользователю. Пустая строка — проблем нет.
    pub advice: &'static str,
}

/// Собрать отчёт о нативном медиастеке.
///
/// Окончательный вердикт («есть ли `RTCPeerConnection`») выдаёт JS — см.
/// `bridge/voice-bridge.js::probeWebRtc`. Здесь только то, что видно из Rust.
pub fn report(setting_enabled: bool) -> WebRtcReport {
    #[cfg(target_os = "linux")]
    {
        let webkit_version = webkit_version();
        let gst_webrtc_present = gst_plugin_present("libgstwebrtc.so");
        let gst_nice_present = gst_plugin_present("libgstnice.so");
        let advice = advice_for(webkit_version.as_deref(), gst_webrtc_present);
        WebRtcReport {
            platform: "linux",
            setting_enabled,
            webkit_version,
            gst_webrtc_present,
            gst_nice_present,
            advice,
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        WebRtcReport {
            platform: std::env::consts::OS,
            setting_enabled,
            webkit_version: None,
            gst_webrtc_present: false,
            gst_nice_present: false,
            advice: "",
        }
    }
}

#[cfg(target_os = "linux")]
fn webkit_version() -> Option<String> {
    // Версию берём из `platform::linux`, чтобы не дублировать unsafe-вызов.
    Some(crate::platform::webkit_version_string())
}

/// Есть ли GStreamer-плагин с таким именем хотя бы в одном стандартном каталоге.
///
/// Ищем файл, а не грузим плагин: цель — подсказать пользователю название
/// пакета, а не устроить загрузку чужого кода в процесс.
#[cfg(target_os = "linux")]
fn gst_plugin_present(file_name: &str) -> bool {
    const DIRS: &[&str] = &[
        "/usr/lib/x86_64-linux-gnu/gstreamer-1.0",
        "/usr/lib/aarch64-linux-gnu/gstreamer-1.0",
        "/usr/lib/gstreamer-1.0",
        "/usr/local/lib/gstreamer-1.0",
    ];
    DIRS.iter()
        .any(|dir| std::path::Path::new(dir).join(file_name).exists())
}

#[cfg(target_os = "linux")]
fn advice_for(webkit_version: Option<&str>, gst_webrtc_present: bool) -> &'static str {
    let _ = webkit_version;
    if gst_webrtc_present {
        // Плагин на месте, но это не значит, что WebKit его использует:
        // решает флаг сборки ENABLE_WEB_RTC.
        "Плагин webrtcbin найден, но ваша сборка WebKitGTK, скорее всего, всё равно без WebRTC. \
         Проверьте голос в браузере по тому же адресу — если там работает, используйте его."
    } else {
        "В системе нет WebRTC в WebKitGTK. Голос и демонстрация работают в браузере \
         по тому же адресу; также можно поставить сборку WebKitGTK с -DENABLE_WEB_RTC=ON."
    }
}
