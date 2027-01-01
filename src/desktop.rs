mod session;
mod update;
use raw_window_handle::*;
use serde_json::{json, Value};
use simdesk::*;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    fs,
    mem::{size_of, zeroed},
    net::Ipv4Addr,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr::null_mut,
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn err() -> String {
    let e = std::io::Error::last_os_error();
    format!("{} ({})", e, e.raw_os_error().unwrap_or_default())
}
fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("SimDesk")
}
fn system(n: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join(n)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn save(c: &Config) -> Result<(), String> {
    let t = dir().join("settings.tmp");
    fs::write(&t, serde_json::to_vec_pretty(c).unwrap())
        .and_then(|_| fs::rename(t, dir().join("settings.json")))
        .map_err(|e| e.to_string())
}
fn startup(on: bool) -> Result<(), String> {
    unsafe {
        let mut k = null_mut();
        let r = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w(r"Software\Microsoft\Windows\CurrentVersion\Run").as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut k,
        );
        if r != 0 {
            return Err(format!("启动设置失败 {r}"));
        }
        let key = w("SimDesk");
        let path = std::env::var_os("SIMDESK_LAUNCH_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_exe().unwrap());
        let v = w(&format!("\"{}\"", path.display()));
        let r = if on {
            RegSetValueExW(
                k,
                key.as_ptr(),
                0,
                REG_SZ,
                v.as_ptr().cast(),
                (v.len() * 2) as _,
            )
        } else {
            RegDeleteValueW(k, key.as_ptr())
        };
        RegCloseKey(k);
        if r == 0 || (!on && r == 2) {
            Ok(())
        } else {
            Err(format!("启动设置失败 {r}"))
        }
    }
}
struct Parent(HWND);
impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        unsafe {
            Ok(WindowHandle::borrow_raw(RawWindowHandle::Win32(
                Win32WindowHandle::new(std::num::NonZeroIsize::new(self.0 as _).unwrap()),
            )))
        }
    }
}
thread_local! {static WEB:RefCell<Option<WebView>>=const{RefCell::new(None)}; static FLAGS:std::cell::Cell<(bool,bool)>=const{std::cell::Cell::new((false,false))};}
fn send(v: Value) {
    WEB.with(|s| {
        if let Some(web) = s.borrow().as_ref() {
            let _ = web.evaluate_script(&format!("window.receive?.({v})"));
        }
    })
}
unsafe fn resize(h: HWND) {
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    WEB.with(|s| {
        if let Some(web) = s.borrow().as_ref() {
            let _ = web.set_bounds(wry::Rect {
                position: wry::dpi::PhysicalPosition::new(0, 0).into(),
                size: wry::dpi::PhysicalSize::new(r.right.max(1) as u32, r.bottom.max(1) as u32)
                    .into(),
            });
        }
    })
}
unsafe fn tray(h: HWND, action: u32, text: &str) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    n.hWnd = h;
    n.uID = 1;
    n.uCallbackMessage = WM_APP + 2;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.hIcon = LoadIconW(GetModuleHandleW(null_mut()), 1 as _);
    if n.hIcon.is_null() {
        n.hIcon = LoadIconW(null_mut(), IDI_APPLICATION)
    }
    for (a, b) in n.szTip.iter_mut().zip(w("SimDesk · 仿真工作站助手")) {
        *a = b
    }
    if !text.is_empty() {
        n.uFlags |= NIF_INFO;
        n.dwInfoFlags = NIIF_INFO;
        for (a, b) in n.szInfoTitle.iter_mut().zip(w("SimDesk · 空闲提醒")) {
            *a = b
        }
        for (a, b) in n.szInfo.iter_mut().take(255).zip(w(text)) {
            *a = b
        }
    }
    Shell_NotifyIconW(action, &n) != 0
}
unsafe fn restore(h: HWND) {
    ShowWindow(h, SW_RESTORE);
    SetForegroundWindow(h);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, a: usize, b: isize) -> isize {
    match msg {
        WM_SIZE => {
            if a == SIZE_MINIMIZED as usize {
                if FLAGS.get().0 {
                    ShowWindow(h, SW_HIDE);
                }
            } else {
                resize(h)
            }
        }
        WM_CLOSE => {
            if FLAGS.get().1 {
                ShowWindow(h, SW_HIDE);
            } else {
                PostQuitMessage(0)
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        WM_DPICHANGED => {
            let r = &*(b as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER,
            );
        }
        m if m == WM_APP + 2 => match b as u32 {
            WM_LBUTTONUP | NIN_BALLOONUSERCLICK => restore(h),
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, 0, 1, w("打开 SimDesk").as_ptr());
                AppendMenuW(menu, 0, 2, w("退出").as_ptr());
                let mut p = zeroed();
                GetCursorPos(&mut p);
                SetForegroundWindow(h);
                match TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    p.x,
                    p.y,
                    0,
                    h,
                    null_mut(),
                ) {
                    1 => restore(h),
                    2 => PostQuitMessage(0),
                    _ => {}
                }
                DestroyMenu(menu);
            }
            _ => {}
        },
        _ => return DefWindowProcW(h, msg, a, b),
    }
    0
}
type Reply = (Station, u64, Sample);
struct App {
    cfg: Config,
    user: String,
    data: HashMap<Ipv4Addr, Sample>,
    busy: HashSet<Ipv4Addr>,
    queue: VecDeque<Station>,
    running: usize,
    tx: mpsc::Sender<Reply>,
    next: Instant,
    generation: u64,
    tray: bool,
    paused: bool,
}
impl App {
    fn sync(&self) {
        let rows:Vec<_>=self.cfg.hosts.iter().map(|h|{
 let s=self.data.get(&h.ip);
 json!({"state":s.map(|x|x.state(h.max)).unwrap_or(if self.paused{"已暂停"}else{"查询中"}),"sample":s,"busy":self.busy.contains(&h.ip)})
 }).collect();
        send(
            json!({"version":env!("CARGO_PKG_VERSION"),"cfg":self.cfg,"rows":rows,"user":self.user,"paused":self.paused,"tray":self.tray,"next":now()+self.next.saturating_duration_since(Instant::now()).as_secs()+1}),
        )
    }
    fn refresh(&mut self, ip: Option<Ipv4Addr>) {
        if ip.is_none() {
            self.next = Instant::now() + Duration::from_secs(self.cfg.seconds as _)
        }
        if !self.paused {
            for h in self
                .cfg
                .hosts
                .iter()
                .filter(|h| ip.is_none() || ip == Some(h.ip))
            {
                if !self.busy.insert(h.ip) {
                    continue;
                }
                self.queue.push_back(h.clone());
            }
        }
        self.launch_next();
        self.sync()
    }
    fn launch_next(&mut self) {
        while !self.paused && self.running < 6 {
            let Some(h) = self.queue.pop_front() else {
                break;
            };
            self.running += 1;
            let (tx, g) = (self.tx.clone(), self.generation);
            std::thread::spawn(move || {
                let mut s = session::probe(&h).unwrap_or_else(|error| Sample {
                    error,
                    ..Default::default()
                });
                s.at = now();
                let _ = tx.send((h, g, s));
            });
        }
    }
    fn reload(&mut self) {
        self.generation += 1;
        self.data.clear();
        self.busy.clear();
        self.queue.clear();
        self.refresh(None)
    }
    fn handle(&mut self, v: Value) -> Result<(), String> {
        let ip = v["ip"].as_str().and_then(|s| s.parse().ok());
        match v["op"].as_str().unwrap_or("") {
            "ready" => self.sync(),
            "refresh" => {
                self.paused = false;
                self.refresh(ip)
            }
            "config" => {
                let mut c: Config =
                    serde_json::from_value(v["cfg"].clone()).map_err(|e| e.to_string())?;
                c.validate()?;
                c.watch.retain(|ip| c.hosts.iter().any(|h| h.ip == *ip));
                if c.startup != self.cfg.startup {
                    startup(c.startup)?
                }
                for h in &self.cfg.hosts {
                    if !c.hosts.iter().any(|x| x.ip == h.ip) {
                        session::clear(&format!("TERMSRV/{}", h.ip))?;
                    }
                }
                save(&c)?;
                let changed = c.hosts.len() != self.cfg.hosts.len()
                    || c.hosts.iter().any(|h| !self.cfg.hosts.contains(h));
                self.cfg = c;
                FLAGS.set((self.tray && self.cfg.minimize, self.tray && self.cfg.hide));
                if changed {
                    self.reload()
                } else {
                    self.next = Instant::now() + Duration::from_secs(self.cfg.seconds as _);
                    self.sync()
                }
            }
            "account" | "clear" => {
                let user = v["user"].as_str().unwrap_or("").trim();
                let pw = v["pw"].as_str().unwrap_or("");
                if v["op"] == "account"
                    && (user.is_empty()
                        || user.contains(['\\', '/', '\0'])
                        || pw.is_empty()
                        || pw.contains('\0'))
                {
                    return Err("请填写工作站本地用户名和密码".into());
                }
                for h in &self.cfg.hosts {
                    session::clear(&format!("TERMSRV/{}", h.ip))?
                }
                if v["op"] == "account" {
                    session::write(session::ACCOUNT, user, &session::Secret(w(pw)))?
                } else {
                    session::clear(session::ACCOUNT)?
                }
                self.user = user.to_owned();
                self.paused = false;
                self.reload();
                send(json!({"msg":"已更新本机凭据"}))
            }
            "connect" => {
                let h = self
                    .cfg
                    .hosts
                    .iter()
                    .find(|h| Some(h.ip) == ip)
                    .ok_or("工作站不在清单")?;
                if v["confirmed"] != true
                    && self.data.get(&h.ip).is_none_or(|s| {
                        !matches!(s.state(h.max), "空闲" | "可用")
                            || now().saturating_sub(s.at) > self.cfg.seconds as u64 + 9
                    })
                {
                    return Err("状态已变化，请刷新后重新确认".into());
                }
                session::connect(h)?;
            }
            _ => return Err("请求无效".into()),
        }
        Ok(())
    }
}
const PAGE: &str = "https://simdesk.localhost/index.html";
fn log_stage(stage: &str) {
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir().join("startup.log"))
    {
        let _ = writeln!(f, "{} {}", now(), stage);
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--session" {
        if let (Ok(ip), Ok(port)) = (args[2].parse::<Ipv4Addr>(), args[3].parse()) {
            if ip.is_private() {
                session::worker(ip, port)
            }
        }
        return;
    }
    unsafe {
        if let Err(e) = run() {
            MessageBoxW(
                null_mut(),
                w(&e).as_ptr(),
                w("SimDesk").as_ptr(),
                MB_ICONERROR,
            );
        }
    }
}
unsafe fn run() -> Result<(), String> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let class = w("SimDesk.Main.1");
    let existing = FindWindowW(class.as_ptr(), null_mut());
    if !existing.is_null() {
        restore(existing);
        return Ok(());
    }
    CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as _);
    fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let cfg: Config = match fs::read(dir().join("settings.json")) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("配置损坏 {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(e.to_string()),
    };
    cfg.validate()?;
    let user = session::credential(session::ACCOUNT)?
        .map(|v| v.0)
        .unwrap_or_default();
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.lpszClassName = class.as_ptr();
    wc.hInstance = GetModuleHandleW(null_mut());
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hIcon = LoadIconW(wc.hInstance, 1 as _);
    RegisterClassW(&wc);
    let scale = GetDpiForSystem() as i32;
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        w("SimDesk  ·  仿真工作站助手  ·  Beta 4").as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        (1090 * scale / 96).min(GetSystemMetrics(SM_CXSCREEN) - 30),
        (680 * scale / 96).min(GetSystemMetrics(SM_CYSCREEN) - 65),
        null_mut(),
        null_mut(),
        wc.hInstance,
        null_mut(),
    );
    if h.is_null() {
        return Err(err());
    }
    let _ = fs::write(dir().join("startup.log"), "SimDesk beta 4\n");
    log_stage("window created");
    ShowWindow(h, SW_SHOW);
    let mut context = WebContext::new(Some(dir().join("WebView-b2")));
    let (tx, rx) = mpsc::channel();
    let parent = Parent(h);
    let web = WebViewBuilder::with_web_context(&mut context)
        .with_https_scheme(true)
        .with_custom_protocol("simdesk".into(), |_, r| {
            let builder = wry::http::Response::builder().header("Cache-Control", "no-store");
            if r.uri().path() == "/index.html" {
                log_stage("embedded document requested");
                builder
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(std::borrow::Cow::Borrowed(
                        include_bytes!("ui.html").as_slice(),
                    ))
                    .unwrap()
            } else {
                builder
                    .status(404)
                    .body(std::borrow::Cow::Borrowed(&[][..]))
                    .unwrap()
            }
        })
        .with_url("simdesk://localhost/index.html")
        .with_additional_browser_args("--disable-gpu")
        .with_on_page_load_handler(|ev, _| {
            log_stage(match ev {
                wry::PageLoadEvent::Started => "navigation started",
                _ => "navigation finished",
            })
        })
        .with_devtools(false)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_navigation_handler(|s| {
            let ok = s == PAGE;
            if !ok {
                log_stage("unexpected navigation blocked")
            }
            ok
        })
        .with_new_window_req_handler(|_| false)
        .with_ipc_handler(move |r| {
            if r.uri().to_string() != PAGE {
                log_stage("unexpected IPC origin");
                return;
            }
            if let Ok(v) = serde_json::from_str::<Value>(r.body()) {
                let _ = tx.send(v);
            }
        })
        .build(&parent)
        .map_err(|e| format!("WebView2 初始化失败，请检查 Edge WebView2 Runtime。{e}"))?;
    WEB.with(|s| *s.borrow_mut() = Some(web));
    resize(h);
    ShowWindow(h, SW_SHOW);
    let mut ok = tray(h, NIM_ADD, "");
    FLAGS.set((ok && cfg.minimize, ok && cfg.hide));
    let (tx, res) = mpsc::channel();
    let (update_tx, update_rx) = mpsc::channel::<Result<String, String>>();
    let mut checking = false;
    let mut app = App {
        cfg,
        user,
        data: Default::default(),
        busy: Default::default(),
        queue: VecDeque::new(),
        running: 0,
        tx,
        next: Instant::now(),
        generation: 0,
        tray: ok,
        paused: false,
    };
    log_stage("webview initialized");
    let started = Instant::now();
    let mut painted = false;
    let mut retry = false;
    let mut warned = false;
    let restart = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
    SetTimer(h, 1, 150, None);
    let mut msg = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == restart {
            ok = tray(h, NIM_ADD, "");
            app.tray = ok;
            FLAGS.set((ok && app.cfg.minimize, ok && app.cfg.hide));
            if !ok {
                restore(h)
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
        for result in update_rx.try_iter() {
            checking = false;
            send(json!({"update":result.unwrap_or_else(|e|format!("检查失败 · {e}"))}));
        }
        for cmd in rx.try_iter() {
            match cmd["op"].as_str() {
                Some("external") => {
                    if let Err(e) = update::open(cmd["target"].as_str().unwrap_or("")) {
                        send(json!({"msg":e}));
                    }
                    continue;
                }
                Some("checkUpdate") => {
                    if !checking {
                        checking = true;
                        let tx = update_tx.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(update::run());
                        });
                    }
                    continue;
                }
                Some("ready") => log_stage("frontend ready"),
                Some("painted") => {
                    if !painted {
                        log_stage("dashboard rendered");
                        painted = true;
                    }
                    continue;
                }
                Some("ui_error") => {
                    log_stage(&format!(
                        "UI script error line {}",
                        cmd["line"].as_u64().unwrap_or(0)
                    ));
                    continue;
                }
                _ => {}
            }
            if let Err(e) = app.handle(cmd) {
                send(json!({"msg":e}));
                app.sync()
            }
        }
        if !painted && !retry && started.elapsed().as_secs() >= 6 {
            retry = true;
            log_stage("retry navigation");
            resize(h);
            WEB.with(|s| {
                if let Some(web) = s.borrow().as_ref() {
                    let _ = web.load_url(PAGE);
                }
            });
        }
        if !painted && !warned && started.elapsed().as_secs() >= 15 {
            warned = true;
            log_stage("render timeout");
            MessageBoxW(
                h,
                w("界面加载超时。请将 %LOCALAPPDATA%\\SimDesk\\startup.log 发给开发人员。")
                    .as_ptr(),
                w("SimDesk · 启动诊断").as_ptr(),
                MB_ICONERROR,
            );
        }
        if Instant::now() >= app.next {
            app.refresh(None)
        }
        for (station, g, s) in res.try_iter() {
            app.running = app.running.saturating_sub(1);
            if g != app.generation {
                app.launch_next();
                continue;
            }
            app.busy.remove(&station.ip);
            let old = app
                .data
                .get(&station.ip)
                .map(|x| x.state(station.max))
                .unwrap_or("");
            if app.cfg.notify(&station, old, s.state(station.max)) {
                let t = format!("{} 已释放登录名额", station.name);
                tray(h, NIM_MODIFY, &t);
                send(json!({"msg":t}));
                if let Err(e) = save(&app.cfg) {
                    send(json!({"msg":e}))
                }
            }
            if s.error.contains("(1326)") || s.error.contains("(1909)") {
                app.paused = true;
                send(json!({"msg":"登录失败，已暂停，请核对工作站账号"}))
            }
            app.data.insert(station.ip, s);
            app.launch_next();
            app.sync()
        }
    }
    tray(h, NIM_DELETE, "");
    WEB.with(|s| s.borrow_mut().take());
    DestroyWindow(h);
    Ok(())
}
