#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(any(windows, test))]
mod applications;
#[cfg(any(windows, test))]
mod exchange;
#[cfg(any(windows, test))]
mod model;

#[cfg(any(windows, test))]
mod pad;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Build this dock for the x86_64-pc-windows-gnu target.");
    std::process::exit(1)
}
