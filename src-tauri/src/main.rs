//! Точка входа. Вся логика — в библиотеке (`lib.rs`), чтобы её можно было
//! переиспользовать и тестировать.

// На Windows в release не показываем консольное окно.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    botyaratalk_desktop_lib::run();
}
