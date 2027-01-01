// Generate a small Win32 icon resource without external artwork.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut data = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
    data.extend(4264u32.to_le_bytes());
    data.extend(22u32.to_le_bytes());
    for v in [40u32, 32, 64, 0x200001, 0, 4096, 0, 0, 0, 0] {
        data.extend(v.to_le_bytes())
    }
    for y in (0i32..32).rev() {
        for x in 0i32..32 {
            let dx = (x - x.clamp(7, 24)).abs();
            let dy = (y - y.clamp(7, 24)).abs();
            let screen = (5..27).contains(&x)
                && (7..22).contains(&y)
                && (!(7..25).contains(&x) || !(9..20).contains(&y));
            let stand = ((14..18).contains(&x) && (22..24).contains(&y))
                || ((10..22).contains(&x) && (24..26).contains(&y));
            data.extend(if dx * dx + dy * dy > 49 {
                [0, 0, 0, 0]
            } else if screen || stand {
                [255; 4]
            } else {
                [239 - y as u8, 162 - y as u8 * 3, 8, 255]
            })
        }
    }
    data.extend([0; 128]);
    fs::write(dir.join("icon.ico"), data).unwrap();
    fs::write(dir.join("icon.rc"), "1 ICON \"icon.ico\"\n").unwrap();
    let gnu = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu";
    let name = if gnu { "icon.o" } else { "icon.res" };
    let r = if gnu {
        Command::new("x86_64-w64-mingw32-windres")
            .args(["icon.rc", "-O", "coff", "-o", name])
            .current_dir(&dir)
            .status()
    } else {
        Command::new("rc.exe")
            .args(["/nologo", "icon.rc"])
            .current_dir(&dir)
            .status()
    };
    if r.is_ok_and(|v| v.success()) {
        println!(
            "cargo:rustc-link-arg-bin=SimDesk={}",
            dir.join(name).display()
        )
    }
}
