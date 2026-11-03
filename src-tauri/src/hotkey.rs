//! Глобальный хоткей микрофона.
//!
//! Плагин `tauri-plugin-global-shortcut` слушает клавиатуру на уровне ОС,
//! поэтому хоткей работает и когда окно свёрнуто. Rust не трогает WebRTC —
//! он только пересылает событие в WebView, а решение «включить/выключить»
//! принимает `src/desktop/mic-bridge.js` на стороне JS.
//!
//! Поддерживаются два режима, переключаемых из JS:
//! * `toggle`  — нажатие `Ctrl+Shift+M` переключает состояние;
//! * `ptt`     — пока клавиша зажата, микрофон включён (push-to-talk).
//!
//! Второй режим — это и есть ответ на вопрос «стоит ли делать PTT»: код
//! отличается на 15 строк, а ощущение от клиента совсем другое.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::AppState;

/// Режим работы хоткея. `AtomicBool` вместо мьютекса: читается из
/// колбэка плагина, который может прийти в любом потоке.
static PTT_MODE: AtomicBool = AtomicBool::new(false);
/// Зажата ли сейчас клавиша в режиме PTT (защита от дребезга).
static PTT_HELD: AtomicBool = AtomicBool::new(false);

pub fn set_ptt_mode(enabled: bool) {
    PTT_MODE.store(enabled, Ordering::SeqCst);
    log::info!("режим хоткея: {}", if enabled { "push-to-talk" } else { "toggle" });
}

pub fn ptt_mode() -> bool {
    PTT_MODE.load(Ordering::SeqCst)
}

/// Зарегистрировать хоткей из конфига. Ошибку не пробрасываем наверх:
/// занятая комбинация не должна мешать запуску приложения — сообщаем в UI.
pub fn register(app: &AppHandle, accelerator: &str) {
    let shortcut: Shortcut = match accelerator.parse() {
        Ok(shortcut) => shortcut,
        Err(error) => {
            log::error!("не разобрал хоткей «{accelerator}»: {error}");
            emit_error(app, format!("Некорректная комбинация «{accelerator}»: {error}"));
            return;
        }
    };

    if let Err(error) = app.global_shortcut().on_shortcut(shortcut, move |app, _shortcut, event| {
        on_shortcut_event(app, event.state);
    }) {
        log::error!("не удалось зарегистрировать хоткей «{accelerator}»: {error}");
        emit_error(
            app,
            format!(
                "Комбинация «{accelerator}» занята другой программой. \
                 Смените её в настройках или закройте конфликтующее приложение."
            ),
        );
        return;
    }

    log::info!("глобальный хоткей зарегистрирован: {accelerator}");
}

/// Перерегистрировать на другую комбинацию (например, если «занято»).
pub fn reregister(app: &AppHandle, accelerator: &str) {
    let _ = app.global_shortcut().unregister_all();
    register(app, accelerator);
}

fn on_shortcut_event<R: tauri::Runtime>(app: &AppHandle<R>, state: ShortcutState) {
    let window = match app.get_webview_window(crate::windows::MAIN_WINDOW) {
        Some(window) => window,
        None => {
            // Главного окна нет (пользователь в экране настройки) — не мешаем.
            return;
        }
    };

    if ptt_mode() {
        match state {
            ShortcutState::Pressed if !PTT_HELD.swap(true, Ordering::SeqCst) => {
                let _ = window.emit(crate::events::PTT_PRESSED, ());
            }
            ShortcutState::Released if PTT_HELD.swap(false, Ordering::SeqCst) => {
                let _ = window.emit(crate::events::PTT_RELEASED, ());
            }
            _ => {}
        }
        return;
    }

    // Toggle-режим: реагируем только на нажатие, автоповтор ОС игнорируем —
    // он приходит как повторные Pressed без Released и «мигал» бы трек.
    if state == ShortcutState::Pressed {
        if PTT_HELD.swap(true, Ordering::SeqCst) {
            return; // удерживают — не повторяем
        }
        let _ = window.emit(crate::events::HOTKEY_TOGGLE, ());
    } else {
        PTT_HELD.store(false, Ordering::SeqCst);
    }
}

fn emit_error<R: tauri::Runtime>(app: &AppHandle<R>, message: String) {
    if let Some(window) = app.get_webview_window(crate::windows::MAIN_WINDOW) {
        let _ = window.emit(crate::events::HOTKEY_ERROR, message.clone());
    }
    // Если окна ещё нет — сохраняем в состояние, чтобы экран настройки показал.
    if let Some(state) = app.try_state::<AppState>() {
        state.set_startup_error(message.clone());
    }
}
