#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod shell;

fn main() -> Result<(), String> {
    shell::run()
}
