//! Системный трей: иконка состояния микрофона + меню.
//!
//! Иконка — визуальный ответ на вопрос «меня слышат?» не переключаясь в окно.
//! Два PNG (зелёный микрофон / красный перечёркнутый) вшиты в бинарь и
//! меняются через `TrayIcon::set_icon` — дёшево, можно дёргать на каждый
//! перекл ючатель.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::state::{AppState, TrayHandles};

pub const TRAY_ID: &str = "main-tray";
pub const MENU_OPEN: &str = "tray-open";
pub const MENU_MIC: &str = "tray-mic";
pub const MENU_PTT: &str = "tray-ptt";
pub const MENU_SERVER: &str = "tray-server";
pub const MENU_QUIT: &str = "tray-quit";

/// Картинки вшиты в бинарь: работают и без распакованного бандла
/// (важно для `cargo run` и AppImage).
const MIC_ON_PNG: &[u8] = include_bytes!("../icons/tray/mic-on.png");
const MIC_OFF_PNG: &[u8] = include_bytes!("../icons/tray/mic-off.png");

fn icon_image(on: bool) -> tauri::Result<tauri::image::Image<'static>> {
    tauri::image::Image::from_bytes(if on { MIC_ON_PNG } else { MIC_OFF_PNG })
}

/// Создать иконку трея. Стартовое состояние — «микрофон выключен».
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Открыть botyaratalk", true, None::<&str>)?;
    let mic = MenuItem::with_id(app, MENU_MIC, "Микрофон: выключен", false, None::<&str>)?;
    let ptt = MenuItem::with_id(app, MENU_PTT, "Режим Push-to-Talk", true, None::<&str>)?;
    // «Настройка подключения» — сюда попадают и когда надо сменить сервер,
    // и когда окно с сервером не открылось (см. `attach_load_failure_handler`).
    let server = MenuItem::with_id(
        app,
        MENU_SERVER,
        "Настройка подключения…",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Выход", true, None::<&str>)?;
    let sep_a = PredefinedMenuItem::separator(app)?;
    let sep_b = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[&open, &mic, &sep_a, &ptt, &server, &sep_b, &quit],
    )?;

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon_image(false)?)
        .menu(&menu)
        // Левый клик — открыть окно, меню — по правой кнопке.
        .show_menu_on_left_click(false)
        .tooltip("botyaratalk — микрофон выключен")
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => crate::windows::focus_main(app),
            MENU_MIC => {
                crate::windows::focus_main(app);
                emit_to_main(app, crate::events::HOTKEY_TOGGLE, ());
            }
            MENU_PTT => {
                // Режим живёт в Rust: переключаем здесь же, чтобы он работал
                // даже если страница не загрузилась (и чтобы подпись в меню
                // не разъезжалась с реальностью).
                let enabled = !crate::hotkey::ptt_mode();
                crate::hotkey::set_ptt_mode(enabled);
                apply_ptt_mode(app, enabled);
                if let Some(window) = app.get_webview_window(crate::windows::MAIN_WINDOW) {
                    let _ = window.emit(crate::events::PTT_TOGGLED, enabled);
                }
            }
            MENU_SERVER => crate::windows::change_server(app),
            MENU_QUIT => {
                log::info!("выход через меню трея");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::windows::focus_main(tray.app_handle());
            }
        })
        .build(app)?;

    if let Some(state) = app.try_state::<AppState>() {
        *state.tray.lock().expect("tray poisoned") = Some(TrayHandles {
            icon: tray,
            mic_item: mic,
            ptt_item: ptt,
        });
    }
    Ok(())
}

/// Обновить иконку, подсказку и подпись пункта меню под состояние микрофона.
pub fn apply_mic_icon<R: tauri::Runtime>(tray: &TrayIcon<R>, on: bool) {
    if let Ok(image) = icon_image(on) {
        let _ = tray.set_icon(Some(image));
    }
    let _ = tray.set_tooltip(Some(if on {
        "botyaratalk — микрофон включён"
    } else {
        "botyaratalk — микрофон выключен"
    }));
}

pub fn apply_mic_state(app: &AppHandle, on: bool) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Some(handles) = state.tray.lock().expect("tray poisoned").as_ref() {
            apply_mic_icon(&handles.icon, on);
            let _ = handles.mic_item.set_text(if on {
                "Микрофон: включён"
            } else {
                "Микрофон: выключен"
            });
        }
    }
}

/// Пункт «Режим Push-to-Talk» — галочка/подпись по факту режима.
pub fn apply_ptt_mode(app: &AppHandle, enabled: bool) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Some(handles) = state.tray.lock().expect("tray poisoned").as_ref() {
            let _ = handles.ptt_item.set_text(if enabled {
                "Режим Push-to-Talk: включён"
            } else {
                "Режим Push-to-Talk: выключен"
            });
        }
    }
}

fn emit_to_main(app: &AppHandle, event: &str, payload: impl serde::Serialize + Clone) {
    if let Some(window) = app.get_webview_window(crate::windows::MAIN_WINDOW) {
        let _ = window.emit(event, payload);
    }
}


#[allow(dead_code)]
fn _assert_wry(_: MenuItem<Wry>) {}
