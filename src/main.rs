#![cfg_attr(target_os = "none", no_std, no_main)]
#[cfg(any(target_os = "none", test))]
mod arena;
#[cfg(target_os = "none")]
mod guest;
#[cfg(not(target_os = "none"))]
mod host;
#[cfg(not(target_os = "none"))]
fn main() -> std::process::ExitCode {
    match host::entry() {
        Ok(code) => std::process::ExitCode::from(code),
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
