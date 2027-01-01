// GNU builds use the WebView2 DLL. MSVC links the loader statically and skips this file.
#![windows_subsystem = "windows"]
use std::{env, fs, io, path::Path, process::Command};
fn unpack(path: &Path, data: &[u8]) -> io::Result<()> {
    if fs::read(path).ok().as_deref() == Some(data) {
        return Ok(());
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, data)?;
    fs::rename(temp, path)
}
fn run() -> io::Result<()> {
    let dir = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap())
        .join("SimDesk")
        .join(env!("BUILD_ID"));
    fs::create_dir_all(&dir)?;
    let exe = dir.join("SimDesk.exe");
    unpack(
        &dir.join("WebView2Loader.dll"),
        include_bytes!(env!("LOADER")),
    )?;
    unpack(&exe, include_bytes!(env!("PROGRAM")))?;
    Command::new(exe)
        .env("SIMDESK_LAUNCH_PATH", env::current_exe()?)
        .spawn()?;
    Ok(())
}
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(h: usize, t: *const u16, s: *const u16, f: u32) -> i32;
}
fn main() {
    if let Err(e) = run() {
        unsafe {
            MessageBoxW(
                0,
                format!("SimDesk 启动失败 {e}\0")
                    .encode_utf16()
                    .collect::<Vec<_>>()
                    .as_ptr(),
                0 as _,
                16,
            );
        }
    }
}
