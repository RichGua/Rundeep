#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;

#[cfg(windows)]
fn main() {
    desktop::open();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("RunDeep Desktop targets Windows. Use cargo test for offline adapter tests.");
    std::process::exit(2);
}
