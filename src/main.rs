#![windows_subsystem = "windows"]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
include!("desktop.rs");
