//! Имена событий Rust → WebView. Один файл, чтобы Rust и JS не разъехались:
//! те же строки продублированы в `src-tauri/bridge/events.js` с ссылкой сюда.
//!
//! Префикс `botyaratalk://` выбран намеренно: он не конфликтует с событиями
//! Tauri и плагинов (`tauri://...`, `plugin:...`).

/// Глобальный хоткей / пункт меню трея: переключить микрофон.
pub const HOTKEY_TOGGLE: &str = "botyaratalk://hotkey/mic-toggle";
/// Push-to-talk: клавишу нажали — микрофон включить.
pub const PTT_PRESSED: &str = "botyaratalk://hotkey/ptt-pressed";
/// Push-to-talk: клавишу отпустили — микрофон выключить.
pub const PTT_RELEASED: &str = "botyaratalk://hotkey/ptt-released";
/// Просьба переключить режим toggle ↔ push-to-talk (из трея).
pub const PTT_TOGGLED: &str = "botyaratalk://hotkey/ptt-toggled";
/// Не удалось зарегистрировать хоткей (комбинацию занял кто-то ещё).
pub const HOTKEY_ERROR: &str = "botyaratalk://hotkey/error";
/// Нажали на системное уведомление — открыть комнату.
pub const NOTIFY_OPEN_ROOM: &str = "botyaratalk://notify/open-room";
/// Сервер меняется (трей → «Сменить сервер…»): сохраните сессию.
pub const SERVER_CHANGING: &str = "botyaratalk://system/server-changing";
