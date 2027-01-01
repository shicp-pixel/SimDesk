use super::*;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use windows_sys::Win32::{
    Security::{Credentials::*, *},
    System::RemoteDesktop::*,
};
pub const ACCOUNT: &str = "SimDesk/Workstation";
pub fn str16(w: &[u16]) -> String {
    String::from_utf16_lossy(w.split(|v| *v == 0).next().unwrap())
}
pub struct Secret(pub Vec<u16>);
impl Drop for Secret {
    fn drop(&mut self) {
        for x in &mut self.0 {
            unsafe { std::ptr::write_volatile(x, 0) }
        }
    }
}
pub fn credential(target: &str) -> Result<Option<(String, Secret, bool)>, String> {
    unsafe {
        let mut p = null_mut();
        if CredReadW(w(target).as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
            return if GetLastError() == 1168 {
                Ok(None)
            } else {
                Err(err())
            };
        }
        let read = |mut q: *mut u16| {
            let mut a = vec![];
            while !q.is_null() && *q != 0 {
                a.push(*q);
                q = q.add(1)
            }
            str16(&a)
        };
        let user = read((*p).UserName);
        let owned = read((*p).Comment) == "SimDesk";
        let mut v = vec![0u16; (*p).CredentialBlobSize as usize / 2 + 1];
        if (*p).CredentialBlobSize > 0 && owned {
            std::ptr::copy_nonoverlapping(
                (*p).CredentialBlob,
                v.as_mut_ptr().cast(),
                (*p).CredentialBlobSize as usize,
            );
        }
        CredFree(p.cast());
        Ok(Some((user, Secret(v), owned)))
    }
}
pub fn write(target: &str, user: &str, pw: &Secret) -> Result<(), String> {
    unsafe {
        let (mut t, mut u, mut comment) = (w(target), w(user), w("SimDesk"));
        let mut c: CREDENTIALW = zeroed();
        c.Type = CRED_TYPE_GENERIC;
        c.TargetName = t.as_mut_ptr();
        c.UserName = u.as_mut_ptr();
        c.Comment = comment.as_mut_ptr();
        c.Persist = CRED_PERSIST_LOCAL_MACHINE;
        c.CredentialBlobSize = ((pw.0.len() - 1) * 2) as _;
        c.CredentialBlob = pw.0.as_ptr() as _;
        if CredWriteW(&c, 0) == 0 {
            Err(err())
        } else {
            Ok(())
        }
    }
}
pub fn clear(target: &str) -> Result<(), String> {
    unsafe {
        if credential(target)?.is_some_and(|v| v.2)
            && CredDeleteW(w(target).as_ptr(), CRED_TYPE_GENERIC, 0) == 0
        {
            return Err(err());
        }
        Ok(())
    }
}
pub fn connect(h: &Station) -> Result<(), String> {
    let key = format!("TERMSRV/{}", h.ip);
    if let Some((user, pw, _)) = credential(ACCOUNT)? {
        if credential(&key)?.is_some_and(|v| !v.2) {
            return Err("此 IP 已有其他 RDP 凭据，未覆盖。请先在 Windows 凭据管理器核对。".into());
        }
        write(&key, &user, &pw)?;
    }
    Command::new(system("mstsc.exe"))
        .arg(format!("/v:{}:{}", h.ip, h.port))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
struct Buffer(*mut std::ffi::c_void);
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { WTSFreeMemory(self.0) }
    }
}
struct Server(HANDLE);
impl Drop for Server {
    fn drop(&mut self) {
        unsafe { WTSCloseServer(self.0) }
    }
}
// This function runs only in a disposable worker. Credentials never enter argv.
unsafe fn query(ip: Ipv4Addr) -> Result<Vec<User>, String> {
    if let Some((user, pw, _)) = credential(ACCOUNT)? {
        let mut token = null_mut();
        if LogonUserW(
            w(&user).as_ptr(),
            w(&ip.to_string()).as_ptr(),
            pw.0.as_ptr(),
            LOGON32_LOGON_NEW_CREDENTIALS,
            LOGON32_PROVIDER_WINNT50,
            &mut token,
        ) == 0
        {
            return Err(err());
        }
        if ImpersonateLoggedOnUser(token) == 0 {
            return Err(err());
        }
        CloseHandle(token);
    }
    let server = Server(WTSOpenServerW(w(&ip.to_string()).as_ptr()));
    if server.0.is_null() {
        return Err(err());
    }
    let (mut rows, mut n) = (null_mut(), 0);
    if WTSEnumerateSessionsW(server.0, 0, 1, &mut rows, &mut n) == 0 {
        return Err(err());
    }
    let _rows = Buffer(rows.cast());
    if n == 0 {
        return Err("未返回会话，请核实查询权限".into());
    }
    let mut users = vec![];
    for v in std::slice::from_raw_parts(rows, n as usize) {
        if v.SessionId == 0 || v.State == WTSListen {
            continue;
        }
        let (mut data, mut size) = (null_mut(), 0);
        if WTSQuerySessionInformationW(server.0, v.SessionId, WTSSessionInfo, &mut data, &mut size)
            == 0
        {
            return Err(err());
        }
        let _data = Buffer(data.cast());
        if (size as usize) < size_of::<WTSINFOW>() {
            return Err("会话信息不完整".into());
        }
        let info = &*data.cast::<WTSINFOW>();
        let name = str16(&info.UserName);
        if name.is_empty() {
            if v.State == WTSActive {
                return Err("无权读取活动账号".into());
            }
            continue;
        }
        users.push(User {
            name,
            state: info.State,
            start: if info.LogonTime > 0 {
                info.LogonTime / 10000 - 11644473600000
            } else {
                0
            },
        });
    }
    Ok(users)
}
pub fn worker(ip: Ipv4Addr, port: u16) {
    let mut s = Sample::default();
    match unsafe { query(ip) } {
        Ok(users) => s.users = users,
        Err(e) => {
            if let Err(t) = TcpStream::connect_timeout(
                &SocketAddr::from((ip, port)),
                Duration::from_millis(900),
            ) {
                s.offline = matches!(t.raw_os_error(), Some(10051 | 10065));
                s.error = format!("{e} · RDP 不可达")
            } else {
                s.error = format!("{e} · RDP 可达")
            }
        }
    }
    println!("{}", serde_json::to_string(&s).unwrap())
}
pub fn probe(h: &Station) -> Result<Sample, String> {
    use std::process::Stdio;
    let mut p = Command::new(std::env::current_exe().unwrap())
        .args(["--session", &h.ip.to_string(), &h.port.to_string()])
        .stdout(Stdio::piped())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut pipe = p.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut bytes = vec![];
        pipe.read_to_end(&mut bytes).map(|_| bytes)
    });
    for _ in 0..80 {
        if let Ok(Some(_)) = p.try_wait() {
            let bytes = reader
                .join()
                .map_err(|_| "会话输出失败")?
                .map_err(|e| e.to_string())?;
            return serde_json::from_slice(&bytes).map_err(|_| "会话查询进程失败".into());
        }
        std::thread::sleep(Duration::from_millis(100))
    }
    let _ = p.kill();
    let _ = p.wait();
    Err("查询超时，请检查网络及 RPC 策略".into())
}
