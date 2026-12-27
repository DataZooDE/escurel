#![forbid(unsafe_code)]
// Hide console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    escurel_desktop_lib::run();
}
