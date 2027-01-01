use super::*;
use std::ffi::c_void;
use windows_sys::Win32::Networking::WinHttp::*;

struct Http(*mut c_void);
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn check_handle(p: *mut c_void) -> Result<Http, String> {
    if p.is_null() {
        Err(err())
    } else {
        Ok(Http(p))
    }
}
fn get(path: &str, accept: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let session = check_handle(WinHttpOpen(
            w("SimDesk-Update").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null_mut(),
            null_mut(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 5000, 6000, 8000) == 0 {
            return Err(err());
        }
        let conn = check_handle(WinHttpConnect(
            session.0,
            w("api.github.com").as_ptr(),
            443,
            0,
        ))?;
        let req = check_handle(WinHttpOpenRequest(
            conn.0,
            w("GET").as_ptr(),
            w(path).as_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let headers = w(&format!("Accept: {accept}\r\nCache-Control: no-cache\r\n"));
        if WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            (headers.len() - 1) as _,
            null_mut(),
            0,
            0,
            0,
        ) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err(err());
        }
        let (mut code, mut len) = (0u32, 4u32);
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null_mut(),
            (&mut code as *mut u32).cast(),
            &mut len,
            null_mut(),
        ) == 0
        {
            return Err(err());
        }
        match code {
            200 => {}
            404 => return Err("仓库未公开、无访问权限或地址不可用（404）。".into()),
            403 | 429 => return Err("GitHub 限制访问或请求过于频繁，请稍后重试。".into()),
            _ => return Err(format!("GitHub HTTP {code}")),
        }
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 16384];
        loop {
            let mut n = 0;
            if WinHttpReadData(req.0, chunk.as_mut_ptr().cast(), chunk.len() as _, &mut n) == 0 {
                return Err(err());
            }
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n as usize]);
            if bytes.len() > 8 * 1024 * 1024 {
                return Err("响应过大".into());
            }
        }
        Ok(bytes)
    }
}
pub fn run() -> Result<String, String> {
    let body = get(
        "/repos/shicp-pixel/SimDesk/releases?per_page=100",
        "application/vnd.github+json",
    )?;
    let mut status = release_status(&body)?;
    if let Ok(toml) = get(
        "/repos/shicp-pixel/SimDesk/contents/Cargo.toml?ref=main",
        "application/vnd.github.raw+json",
    ) {
        let raw = String::from_utf8_lossy(&toml);
        if let Some(v) = raw.lines().find_map(|l| {
            let (k, x) = l.split_once('=')?;
            if k.trim() != "version" {
                return None;
            }
            semver::Version::parse(x.trim().trim_matches('"')).ok()
        }) {
            status.push_str(&format!(" main 源码版本为 v{v}。"))
        }
    }
    Ok(status)
}
pub fn open(target: &str) -> Result<(), String> {
    let link = match target {
        "profile" => "https://github.com/shicp-pixel",
        "repo" => "https://github.com/shicp-pixel/SimDesk",
        "releases" => "https://github.com/shicp-pixel/SimDesk/releases",
        _ => return Err("链接无效".into()),
    };
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            w("open").as_ptr(),
            w(link).as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOW,
        )
    };
    if r as isize <= 32 {
        Err("无法打开默认浏览器".into())
    } else {
        Ok(())
    }
}
