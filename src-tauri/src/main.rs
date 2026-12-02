//! The app's entry point.
// no console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    sibawayh_app_lib::exit_code(sibawayh_app_lib::run())
}
