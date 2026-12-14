#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod shell;
#[cfg(windows)]
mod web;

fn main() -> Result<(), String> {
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--web")) {
        return web::run();
    }
    shell::run()
}
