#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod catalog;
mod community;
mod dem;
mod hotspot;
mod meshtastic;
mod ocr;
mod opds;
mod radio_sdr;
mod recovery_usb;
mod reticulum;
mod router_graph;
mod routes;
mod supervisor;
mod sync;
mod tls;
mod torrent;
mod usb_ops;

use std::{
    collections::{HashMap, HashSet},
    env,
    net::SocketAddr,
    sync::{
        atomic::{AtomicBool, AtomicU64},
        Arc,
    },
};
#[cfg(feature = "gui")]
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Theme, WindowBuilder},
};
use tokio::sync::{broadcast, Mutex, Notify, RwLock, Semaphore};
#[cfg(feature = "gui")]
use wry::{WebContext, WebViewBuilder};
#[cfg(all(feature = "gui", target_os = "windows"))]
use tao::platform::windows::WindowExtWindows;
#[cfg(all(feature = "gui", not(any(target_os = "windows", target_os = "macos"))))]
use tao::platform::unix::WindowExtUnix;
#[cfg(all(feature = "gui", not(any(target_os = "windows", target_os = "macos"))))]
use wry::WebViewBuilderExtUnix;

use routes::{build_router, generate_lan_pin, reload_map_archives, AppState, GuiProxy, LanChatMsg};
use supervisor::{app_config_dir, find_default_usb_root, Supervisor};

#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub enum WindowCmd {
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
    SetDecorations(bool),
    OpenPdf(String),
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
fn extract_kiwix_pdf_path_from_uri(uri: &str) -> Option<String> {
    if uri.contains("__raw=1") || uri.contains("__dl=1") {
        return None;
    }
    let after_scheme = uri
        .strip_prefix("http://")
        .or_else(|| uri.strip_prefix("https://"))
        .and_then(|s| s.find('/').map(|idx| &s[idx..]))
        .unwrap_or(uri);
    if let Some(frag) = after_scheme.strip_prefix("/kiwix/viewer#") {
        let path_part = frag.split(['?', '#']).next().unwrap_or(frag);
        if path_part.to_ascii_lowercase().ends_with(".pdf") {
            return Some(format!("/kiwix/content/{}", path_part.trim_start_matches('/')));
        }
    }
    if after_scheme.starts_with("/kiwix/") {
        let path_part = after_scheme.split(['?', '#']).next().unwrap_or(after_scheme);
        if path_part.to_ascii_lowercase().ends_with(".pdf") {
            return Some(after_scheme.to_string());
        }
    }
    None
}

#[cfg(all(feature = "gui", target_os = "windows"))]
fn apply_windows_dark_titlebar(hwnd_raw: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let hwnd = hwnd_raw as HWND;
    unsafe {
        let dark: i32 = 1;
        // DWMWA_USE_IMMERSIVE_DARK_MODE (20 on Win10 20H1+/Win11, 19 on older Win10)
        let _ = DwmSetWindowAttribute(hwnd, 20, &dark as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, 19, &dark as *const _ as *const _, 4);
        // Win11 caption/border/text colors in COLORREF (0x00BBGGRR): #080e1d, #1e293b, #f8fafc
        let caption: u32 = 0x001D0E08;
        let border: u32 = 0x003B291E;
        let text: u32 = 0x00FCFAF8;
        let _ = DwmSetWindowAttribute(hwnd, 35, &caption as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, 34, &border as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, 36, &text as *const _ as *const _, 4);
    }
}

#[cfg(all(feature = "gui", not(any(target_os = "windows", target_os = "macos"))))]
/// Wipe stale WebKitGTK HTTP cache whenever the portal binary updates so old redirects never linger.
fn invalidate_stale_webkit_cache() {
    let cache_base = env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")));
    let Some(base) = cache_base else { return };
    let stamp = match env::current_exe().and_then(|p| std::fs::metadata(p)) {
        Ok(m) => {
            let secs = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            format!("v3:{}:{}", m.len(), secs)
        }
        Err(_) => "v3".to_string(),
    };
    let mut dirs_to_check = vec![
        base.join("SIGINAK_LINUX"),
        base.join("siginak-app"),
        app_config_dir().join("WebViewData"),
    ];
    if let Some(exe_name) = env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
    {
        let p = base.join(&exe_name);
        if !dirs_to_check.contains(&p) {
            dirs_to_check.push(p);
        }
    }
    for dir in dirs_to_check {
        let stamp_file = dir.join("siginak_cache_stamp");
        let existing = std::fs::read_to_string(&stamp_file).unwrap_or_default();
        if existing.trim() != stamp {
            let _ = std::fs::remove_dir_all(dir.join("WebKitCache"));
            let _ = std::fs::remove_dir_all(dir.join("CacheStorage"));
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&stamp_file, &stamp);
        }
    }
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
fn resolve_download_filename(uri: &str, dst: &std::path::Path) -> String {
    if let Some(name) = dst
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(".."))
    {
        return name.to_string();
    }
    extract_download_filename(uri)
}

#[allow(deprecated)]
fn extract_download_filename(uri: &str) -> String {
    if let Some(q) = uri.split('?').nth(1) {
        let q_part = q.split('#').next().unwrap_or(q);
        for kv in q_part.split('&') {
            if let Some((k, v)) = kv.split_once('=') {
                if k == "file" && !v.is_empty() {
                    let dec = percent_decode_str(v);
                    if let Some(name) = dec.rsplit(['/', '\\']).next().filter(|s| !s.is_empty() && !s.contains("..")) {
                        return name.to_string();
                    }
                }
            }
        }
    }
    uri.split(['?', '#'])
        .next()
        .and_then(|s| s.rsplit('/').next())
        .filter(|s| !s.is_empty() && !s.contains(".."))
        .unwrap_or("siginak_indirilen_dosya.pdf")
        .to_string()
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
fn percent_decode_str(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                bytes.push(v);
                i += 3;
                continue;
            }
        } else if b[i] == b'+' {
            bytes.push(b' ');
            i += 1;
            continue;
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).to_string()
}

fn append_boot_log(msg: &str) {
    use std::io::Write;
    let log_dir = app_config_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("boot.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(meta) = std::fs::metadata(&log_path) {
        if meta.len() > 262_144 {
            let _ = std::fs::write(&log_path, b"");
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

#[cfg(target_os = "windows")]
fn win_message_box(title: &str, body: &str, flags: u32) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let mut t: Vec<u16> = std::ffi::OsStr::new(title).encode_wide().collect();
    t.push(0);
    let mut b: Vec<u16> = std::ffi::OsStr::new(body).encode_wide().collect();
    b.push(0);
    unsafe {
        MessageBoxW(std::ptr::null_mut(), b.as_ptr(), t.as_ptr(), flags);
    }
}

#[cfg(target_os = "windows")]
pub fn open_url_in_system_browser(url: &str) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let mut op: Vec<u16> = std::ffi::OsStr::new("open").encode_wide().collect();
    op.push(0);
    let mut target: Vec<u16> = std::ffi::OsStr::new(url).encode_wide().collect();
    target.push(0);
    let h = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (h as isize) <= 32 {
        if std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn().is_err() {
            let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
        }
    }
}

#[cfg(target_os = "macos")]
pub fn open_url_in_system_browser(url: &str) {
    use std::process::Stdio;
    let _ = std::process::Command::new("open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn open_url_in_system_browser(url: &str) {
    use std::process::Stdio;
    for bin in ["xdg-open", "sensible-browser", "x-www-browser", "firefox", "chromium", "chromium-browser", "google-chrome"] {
        if let Ok(child) = std::process::Command::new(bin)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            drop(child);
            return;
        }
    }
}

fn has_desktop_display() -> bool {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        true
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some()
    }
}

fn wait_for_shutdown_signal(rt: &tokio::runtime::Runtime, state: &Arc<AppState>) {
    rt.block_on(async {
        #[cfg(unix)]
        {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = async {
                    if let Some(ref mut sig) = term {
                        sig.recv().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {}
            }
        }
        #[cfg(not(unix))]
        {
            tokio::signal::ctrl_c().await.ok();
        }
        state.sup.lock().await.shutdown_all().await;
    });
    supervisor::emergency_kill_all_sync();
}

#[cfg(target_os = "windows")]
fn install_windows_crash_hook(headless: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
    if headless {
        return;
    }
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "bilinmeyen konum".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Beklenmeyen iç hata".into()
        };
        let detail = format!("PANIC at {loc}: {payload}");
        append_boot_log(&detail);
        let log_path = app_config_dir().join("boot.log");
        win_message_box(
            "SIĞINAK PORTAL — Başlatma Hatası",
            &format!(
                "SIĞINAK PORTAL beklenmeyen bir hatayla karşılaştı:\n\n{payload}\n({loc})\n\nGünlük dosyası:\n{}\n\nTarayıcı yedeği için BASLAT_WINDOWS.bat ile veya '--headless' parametresiyle çalıştırabilirsiniz.",
                log_path.display()
            ),
            MB_OK | MB_ICONERROR,
        );
    }));
}

fn bind_loopback_with_fallback(
    rt: &tokio::runtime::Runtime,
    preferred: u16,
) -> Result<(tokio::net::TcpListener, u16), String> {
    let mut candidates = vec![preferred];
    if env::var_os("SIGINAK_STRICT_PORT").is_none() {
        for p in 8081..=8099 {
            if p != preferred {
                candidates.push(p);
            }
        }
        candidates.push(0);
    }
    let mut last_err = String::new();
    for port in candidates {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        match rt.block_on(tokio::net::TcpListener::bind(addr)) {
            Ok(l) => {
                let actual = l.local_addr().map(|a| a.port()).unwrap_or(port);
                return Ok((l, actual));
            }
            Err(e) => {
                last_err = format!("{addr}: {e}");
            }
        }
    }
    Err(last_err)
}

fn main() {
    let web_mode = env::args().any(|a| a == "--web" || a == "--browser")
        || env::var_os("SIGINAK_WEB_MODE").is_some();
    let explicit_headless = env::args().any(|a| a == "--headless") || env::var_os("SIGINAK_HEADLESS").is_some();
    let headless = if cfg!(not(feature = "gui")) {
        true
    } else {
        explicit_headless || (web_mode && !has_desktop_display())
    };
    #[cfg(target_os = "windows")]
    install_windows_crash_hook(explicit_headless);

    append_boot_log(&format!(
        "boot start (headless={headless}, web_mode={web_mode}, exe={})",
        env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
    ));

    let _ = rustls::crypto::ring::default_provider().install_default();

    let rt = Arc::new(
        match tokio::runtime::Builder::new_multi_thread()
            .worker_threads(6)
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("tokio runtime başlatılamadı: {e}");
                append_boot_log(&msg);
                #[cfg(target_os = "windows")]
                if !headless {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
                    win_message_box("SIĞINAK PORTAL — Hata", &msg, MB_OK | MB_ICONERROR);
                }
                return;
            }
        },
    );

    let usb_root = find_default_usb_root();
    append_boot_log(&format!("usb_root={}", usb_root.display()));
    let sup = Supervisor::new(usb_root.clone());
    let initial_window_mode = sup.settings.window_mode.clone();
    let _initial_wm_ref = &initial_window_mode;
    let initial_kiosk = sup.settings.kiosk_enabled;
    let auto_start_workers = sup.settings.auto_start_workers;
    let auto_start_ai = sup.settings.auto_start_ai;
    let hotspot_init_ssid = hotspot::sanitize_ssid(&sup.settings.hotspot_ssid);
    let hotspot_init_pass = hotspot::sanitize_wpa_password(&sup.settings.hotspot_password)
        .unwrap_or_else(|_| hotspot::default_hotspot_password());
    let lan_ip = local_ip_address::local_ip().map(|ip| ip.to_string()).unwrap_or_else(|_| "127.0.0.1".into());
    let cert_dir = app_config_dir().join("certs");
    let (ca_pem, leaf_pem, leaf_key) = tls::ensure_local_tls(&cert_dir, &lan_ip).unwrap_or_else(|e| {
        eprintln!("TLS CA/sertifika oluşturulamadı: {e}");
        Default::default()
    });

    let preferred_port: u16 = env::var("SIGINAK_PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8080);
    let (loopback_listener, http_port) = match bind_loopback_with_fallback(&rt, preferred_port) {
        Ok(res) => res,
        Err(e) => {
            let msg = format!("Yerel sunucu portu (127.0.0.1:{preferred_port}) açılamadı: {e}");
            append_boot_log(&msg);
            eprintln!("KRİTİK: {msg}");
            #[cfg(target_os = "windows")]
            if !headless {
                use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
                win_message_box("SIĞINAK PORTAL — Port Hatası", &msg, MB_OK | MB_ICONERROR);
            }
            return;
        }
    };
    append_boot_log(&format!("loopback HTTP bound on 127.0.0.1:{http_port}"));
    let https_port: u16 = env::var("SIGINAK_HTTPS_PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8443);

    let (chat_tx, _) = broadcast::channel::<LanChatMsg>(128);
    #[cfg(feature = "gui")]
    let event_loop = if !headless {
        Some(EventLoopBuilder::<WindowCmd>::with_user_event().build())
    } else {
        None
    };
    #[cfg(feature = "gui")]
    let window_tx: GuiProxy = event_loop.as_ref().map(|el| el.create_proxy());
    #[cfg(not(feature = "gui"))]
    let window_tx: GuiProxy = None;

    // Pre-start lightweight background workers if USB exists (non-blocking)
    let start_workers = auto_start_workers && supervisor::is_usb_root_candidate(&usb_root);

    let usb_alive_init = usb_root.is_dir() && supervisor::is_usb_root_candidate(&usb_root);
    let state = Arc::new(AppState {
        sup: Mutex::new(sup),
        vector_pm: RwLock::new(None),
        sat_pm: RwLock::new(None),
        world_pm: RwLock::new(None),
        emea_pm: RwLock::new(None),
        dem: Arc::new(dem::DemEngine::new(vec![usb_root.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm")])),
        road_graph: RwLock::new(None),
        road_load_lock: Mutex::new(()),
        refresh_lock: Mutex::new(()),
        scan_lock: Mutex::new(()),
        hotplug_busy: AtomicBool::new(false),
        scan_bg_busy: AtomicBool::new(false),
        downloads: Arc::new(RwLock::new(HashMap::new())),
        cancels: Arc::new(RwLock::new(Default::default())),
        dl_sem: Arc::new(Semaphore::new(3)),
        client: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest"),
        dl_client: crate::catalog::build_fast_dl_client(),
        ca_pem,
        lan_ip,
        lan_enabled: AtomicBool::new(false),
        lan_pin: RwLock::new(generate_lan_pin()),
        lan_sessions: RwLock::new(HashSet::new()),
        usb_alive: AtomicBool::new(usb_alive_init),
        last_hotplug_probe_ms: AtomicU64::new(0),
        http_port,
        https_port,
        chat_tx,
        chat_history: Mutex::new(Vec::new()),
        lan_toggle_notify: Notify::new(),
        ocr: ocr::OcrState::new(),
        window_tx: window_tx.clone(),
        battery_sim: RwLock::new(None),
        eco_active: AtomicBool::new(false),
        hotspot_cfg: RwLock::new(hotspot::HotspotConfig {
            ssid: hotspot_init_ssid,
            password: hotspot_init_pass,
            ..Default::default()
        }),
        hotspot_sim: RwLock::new(None),
        hotspot_captive: AtomicBool::new(false),
        sync_last: RwLock::new(None),
        mesh: Arc::new(meshtastic::MeshGateway::new()),
        clone_state: Arc::new(RwLock::new(usb_ops::UsbCloneProgress::default())),
        clone_cancel: Arc::new(AtomicBool::new(false)),
        kiosk_active: AtomicBool::new(initial_kiosk),
    });

    // Bind primary loopback Axum server BEFORE launching WebView or heavy USB I/O
    let app_loop = build_router(state.clone());
    rt.spawn(async move {
        if let Err(e) = axum::serve(
            loopback_listener,
            app_loop.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        {
            eprintln!("HTTP loopback sunucu hatası: {e}");
        }
    });

    let st_pre = state.clone();
    rt.spawn(async move {
        routes::spawn_status_prewarm(st_pre);
    });
    routes::spawn_battery_eco_monitor(state.clone(), rt.handle().clone());
    ocr::spawn_auto_ocr_watcher(state.clone(), rt.handle().clone());
    if headless {
        rt.block_on(reload_map_archives(state.clone(), &usb_root));
    } else {
        let st_maps = state.clone();
        let ur_maps = usb_root.clone();
        rt.spawn(async move {
            reload_map_archives(st_maps, &ur_maps).await;
        });
    }
    if start_workers {
        let st_boot = state.clone();
        let is_gui = !headless;
        rt.spawn(async move {
            // Stagger USB child launches so cold boot never chokes Windows USB/Defender I/O.
            {
                let mut s = st_boot.sup.lock().await;
                let _ = s.start_kiwix().await;
            }
            routes::spawn_kiwix_enrichment_if_needed(st_boot.clone());
            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
            {
                let mut s = st_boot.sup.lock().await;
                let _ = s.start_argos().await;
            }
            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
            {
                let mut s = st_boot.sup.lock().await;
                let _ = s.start_rag().await;
            }
            if is_gui && auto_start_ai {
                let (free_gb, ai_cfg) = {
                    let s = st_boot.sup.lock().await;
                    let mut sys = sysinfo::System::new();
                    sys.refresh_memory();
                    let fg = (sys.available_memory() as f64) / 1_073_741_824.0;
                    (fg, s.ai_config.clone())
                };
                if free_gb >= 6.0 {
                    // Defer GGUF mmap slightly so UI, map, Kiwix & PDF catalog stay instant.
                    tokio::time::sleep(std::time::Duration::from_millis(4200)).await;
                    let mut s = st_boot.sup.lock().await;
                    let _ = s.start_ai(ai_cfg).await;
                }
            }
        });
    }

    // Dynamic LAN + HTTPS manager (toggles 0.0.0.0:http_port & 0.0.0.0:https_port cleanly)
    let st_lan = state.clone();
    rt.spawn(async move {
        let mut http_handle: Option<tokio::task::JoinHandle<()>> = None;
        let mut https_handle: Option<axum_server::Handle> = None;
        let tls_cfg = axum_server::tls_rustls::RustlsConfig::from_pem(leaf_pem, leaf_key).await.ok();
        loop {
            let want = st_lan.lan_enabled.load(std::sync::atomic::Ordering::SeqCst);
            if want && http_handle.is_none() {
                let router_http = build_router(st_lan.clone());
                let ip = st_lan.lan_ip.parse::<std::net::IpAddr>().unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
                if ip != std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST) {
                    let addr_h = SocketAddr::new(ip, st_lan.http_port);
                    http_handle = Some(tokio::spawn(async move {
                        match tokio::net::TcpListener::bind(addr_h).await {
                            Ok(l) => {
                                let _ = axum::serve(
                                    l,
                                    router_http.into_make_service_with_connect_info::<SocketAddr>(),
                                )
                                .await;
                            }
                            Err(e) => eprintln!("LAN HTTP bağlanamadı ({addr_h}): {e}"),
                        }
                    }));
                }
                if let Some(ref cfg) = tls_cfg {
                    let router_https = build_router(st_lan.clone());
                    let h = axum_server::Handle::new();
                    https_handle = Some(h.clone());
                    let cfg_c = cfg.clone();
                    let addr_s = SocketAddr::from(([0, 0, 0, 0], st_lan.https_port));
                    tokio::spawn(async move {
                        if let Err(e) = axum_server::bind_rustls(addr_s, cfg_c)
                            .handle(h)
                            .serve(router_https.into_make_service_with_connect_info::<SocketAddr>())
                            .await
                        {
                            eprintln!("LAN HTTPS bağlanamadı ({addr_s}): {e}");
                        }
                    });
                }
            } else if !want && (http_handle.is_some() || https_handle.is_some()) {
                if let Some(jh) = http_handle.take() { jh.abort(); }
                if let Some(hh) = https_handle.take() { hh.shutdown(); }
            }
            st_lan.lan_toggle_notify.notified().await;
        }
    });

    if headless {
        let web_url = format!("http://127.0.0.1:{http_port}/");
        println!("SIGINAK_HEADLESS_READY {}", web_url);
        if web_mode && env::var_os("SIGINAK_NO_BROWSER_SPAWN").is_none() {
            open_url_in_system_browser(&web_url);
        }
        wait_for_shutdown_signal(&rt, &state);
        return;
    }

    #[cfg(feature = "gui")]
    {
        if web_mode {
            let web_url = format!("http://127.0.0.1:{http_port}/?web=1");
            append_boot_log(&format!("launching dedicated --web browser mode: {web_url}"));
            if env::var_os("SIGINAK_NO_BROWSER_SPAWN").is_none() {
                open_url_in_system_browser(&web_url);
            }
            let event_loop = event_loop.expect("gui event loop");
            match WindowBuilder::new()
                .with_title(&format!("SIĞINAK PORTAL — Web Tarayıcı Modu ({web_url}) — Kapatırsanız sunucu durur"))
                .with_inner_size(tao::dpi::LogicalSize::new(560.0, 120.0))
                .with_theme(Some(Theme::Dark))
                .with_decorations(true)
                .with_resizable(true)
                .build(&event_loop)
            {
                Ok(window) => {
                    #[cfg(target_os = "windows")]
                    apply_windows_dark_titlebar(window.hwnd());
                    let _keep = state.clone();
                    event_loop.run(move |event, _, control_flow| {
                        *control_flow = ControlFlow::Wait;
                        if matches!(event, Event::WindowEvent { event: WindowEvent::CloseRequested, .. }) {
                            window.set_visible(false);
                            supervisor::emergency_kill_all_sync();
                            *control_flow = ControlFlow::Exit;
                        }
                    });
                }
                Err(e) => {
                    append_boot_log(&format!("--web control window skipped ({e}), staying alive headless"));
                    wait_for_shutdown_signal(&rt, &state);
                }
            }
            return;
        }
        let event_loop = event_loop.expect("gui event loop");
        let use_system_decor = initial_window_mode == "system";
        let window = match WindowBuilder::new()
            .with_title("SIĞINAK PORTAL — Çevrimdışı Bilgi, Harita & Yapay Zeka")
            .with_inner_size(tao::dpi::LogicalSize::new(1480.0, 920.0))
            .with_theme(Some(Theme::Dark))
            .with_decorations(use_system_decor)
            .with_resizable(true)
            .build(&event_loop)
        {
            Ok(w) => w,
            Err(e) => {
                let msg = format!("Pencere oluşturulamadı: {e}");
                append_boot_log(&msg);
                #[cfg(target_os = "windows")]
                {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
                    let url = format!("http://127.0.0.1:{http_port}/");
                    open_url_in_system_browser(&url);
                    win_message_box(
                        "SIĞINAK PORTAL — Pencere Hatası",
                        &format!("{msg}\n\nTarayıcı üzerinden erişim denendi: {url}"),
                        MB_OK | MB_ICONERROR,
                    );
                }
                return;
            }
        };

        #[cfg(target_os = "windows")]
        apply_windows_dark_titlebar(window.hwnd());

        let url = format!("http://127.0.0.1:{}/", http_port);
        let build_wv_with_dir = |data_dir: std::path::PathBuf| -> Result<(WebContext, wry::WebView), wry::Error> {
            let _ = std::fs::create_dir_all(&data_dir);
            let mut web_ctx = WebContext::new(Some(data_dir));
            let ipc_proxy = window_tx.clone();
            let dl_proxy = window_tx.clone();
            let nw_proxy = window_tx.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut web_ctx)
                .with_background_color((8, 14, 29, 255))
                .with_ipc_handler(move |req| {
                    if let Some(ref p) = ipc_proxy {
                        match req.body().as_str() {
                            "win:drag" => { let _ = p.send_event(WindowCmd::Drag); }
                            "win:minimize" => { let _ = p.send_event(WindowCmd::Minimize); }
                            "win:maximize" => { let _ = p.send_event(WindowCmd::ToggleMaximize); }
                            "win:close" => { let _ = p.send_event(WindowCmd::Close); }
                            "win:decorations:on" => { let _ = p.send_event(WindowCmd::SetDecorations(true)); }
                            "win:decorations:off" => { let _ = p.send_event(WindowCmd::SetDecorations(false)); }
                            _ => {}
                        }
                    }
                })
                .with_url(&url)
                .with_download_started_handler(move |uri, dst| {
                    if let Some(pdf_rel) = extract_kiwix_pdf_path_from_uri(&uri) {
                        if let Some(ref p) = dl_proxy {
                            let _ = p.send_event(WindowCmd::OpenPdf(pdf_rel));
                        }
                        return false;
                    }
                    let fname = resolve_download_filename(&uri, dst);
                    if dst.as_os_str().is_empty() || dst.is_relative() {
                        let dl_dir = env::var_os("USERPROFILE")
                            .or_else(|| env::var_os("HOME"))
                            .map(|h| std::path::PathBuf::from(h).join("Downloads"))
                            .unwrap_or_else(std::env::temp_dir);
                        let _ = std::fs::create_dir_all(&dl_dir);
                        *dst = dl_dir.join(fname);
                    } else if let Some(p) = dst.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    true
                })
                .with_new_window_req_handler(move |uri, _| {
                    if let Some(pdf_rel) = extract_kiwix_pdf_path_from_uri(&uri) {
                        if let Some(ref p) = nw_proxy {
                            let _ = p.send_event(WindowCmd::OpenPdf(pdf_rel));
                        }
                        return wry::NewWindowResponse::Deny;
                    }
                    wry::NewWindowResponse::Allow
                });

            #[cfg(any(target_os = "windows", target_os = "macos"))]
            let wv = builder.build(&window)?;
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            let wv = {
                invalidate_stale_webkit_cache();
                let vbox = window.default_vbox().expect("gtk vbox");
                builder.build_gtk(vbox)?
            };
            Ok((web_ctx, wv))
        };

        let web_data_dir = app_config_dir().join("WebViewData");
        #[cfg(target_os = "windows")]
        let (_web_ctx_hold, webview_opt): (Option<WebContext>, Option<wry::WebView>) = match build_wv_with_dir(web_data_dir) {
            Ok((ctx, wv)) => {
                append_boot_log("WebView2 initialized cleanly");
                (Some(ctx), Some(wv))
            }
            Err(first_err) => {
                append_boot_log(&format!("WebView2 primary init failed: {first_err}"));
                let first_s = format!("{first_err}");
                let runtime_missing = first_s.contains("0x80070002") || first_s.to_ascii_lowercase().contains("not found");
                let retry_res = if !runtime_missing {
                    let tmp_wv = env::temp_dir().join(format!("SIGINAK_WV2_{}", std::process::id()));
                    build_wv_with_dir(tmp_wv)
                } else {
                    Err(first_err)
                };
                match retry_res {
                    Ok((ctx, wv)) => {
                        append_boot_log("WebView2 initialized via temp fallback profile");
                        (Some(ctx), Some(wv))
                    }
                    Err(e) => {
                        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};
                        append_boot_log(&format!("WebView2 unavailable, switching to browser fallback: {e}"));
                        open_url_in_system_browser(&url);
                        window.set_decorations(true);
                        window.set_inner_size(tao::dpi::LogicalSize::new(560.0, 140.0));
                        window.set_title(&format!("SIĞINAK PORTAL — Tarayıcı Modu ({url}) — Çıkış için kapatın"));
                        #[cfg(target_os = "windows")]
                        apply_windows_dark_titlebar(window.hwnd());
                        win_message_box(
                            "SIĞINAK PORTAL — Tarayıcı Modu",
                            &format!(
                                "Microsoft Edge WebView2 başlatılamadı ({e}).\n\nSIĞINAK PORTAL varsayılan tarayıcınızda açıldı:\n{url}\n\nİşiniz bitince arka plandaki bu küçük 'SIĞINAK PORTAL' penceresini kapatabilirsiniz."
                            ),
                            MB_OK | MB_ICONWARNING,
                        );
                        (None, None)
                    }
                }
            }
        };
        #[cfg(not(target_os = "windows"))]
        let (_web_ctx_hold, webview_opt): (Option<WebContext>, Option<wry::WebView>) = {
            let (ctx, wv) = build_wv_with_dir(web_data_dir).expect("webview");
            (Some(ctx), Some(wv))
        };

        let _st_exit = state.clone();
        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            let _keep_ctx = &_web_ctx_hold;
            if webview_opt.is_none() {
                if matches!(event, Event::WindowEvent { event: WindowEvent::CloseRequested, .. }) {
                    window.set_visible(false);
                    supervisor::emergency_kill_all_sync();
                    *control_flow = ControlFlow::Exit;
                }
                return;
            }
            match event {
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                    window.set_visible(false);
                    supervisor::emergency_kill_all_sync();
                    *control_flow = ControlFlow::Exit;
                }
                Event::UserEvent(cmd) => match cmd {
                    WindowCmd::Drag => { let _ = window.drag_window(); }
                    WindowCmd::Minimize => { window.set_minimized(true); }
                    WindowCmd::ToggleMaximize => { window.set_maximized(!window.is_maximized()); }
                    WindowCmd::SetDecorations(d) => {
                        window.set_decorations(d);
                        #[cfg(target_os = "windows")]
                        apply_windows_dark_titlebar(window.hwnd());
                    }
                    WindowCmd::OpenPdf(pdf_rel) => {
                        if let Some(ref wv) = webview_opt {
                            let js = format!(
                                "window.postMessage({{type:'siginak_open_pdf',url:{}}},'*');",
                                serde_json::to_string(&pdf_rel).unwrap_or_else(|_| "\"\"".into())
                            );
                            let _ = wv.evaluate_script(&js);
                        }
                    }
                    WindowCmd::Close => {
                        window.set_visible(false);
                        supervisor::emergency_kill_all_sync();
                        *control_flow = ControlFlow::Exit;
                    }
                },
                _ => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::extract_kiwix_pdf_path_from_uri;

    #[test]
    fn kiwix_pdf_uri_extraction_handles_direct_viewer_and_raw() {
        assert_eq!(
            extract_kiwix_pdf_path_from_uri("http://127.0.0.1:8080/kiwix/content/survivorlibrary.com_en_all_2026-09/www.survivorlibrary.com/library/swine.pdf"),
            Some("/kiwix/content/survivorlibrary.com_en_all_2026-09/www.survivorlibrary.com/library/swine.pdf".into())
        );
        assert_eq!(
            extract_kiwix_pdf_path_from_uri("http://127.0.0.1:8080/kiwix/viewer#survivorlibrary.com_en_all_2026-09/www.survivorlibrary.com/library/swine.pdf"),
            Some("/kiwix/content/survivorlibrary.com_en_all_2026-09/www.survivorlibrary.com/library/swine.pdf".into())
        );
        assert_eq!(
            extract_kiwix_pdf_path_from_uri("http://127.0.0.1:8080/kiwix/content/survivorlibrary.com_en_all_2026-09/www.survivorlibrary.com/library/swine.pdf?__raw=1"),
            None
        );
        assert_eq!(
            extract_kiwix_pdf_path_from_uri("http://127.0.0.1:8080/kiwix/content/survivorlibrary.com_en_all_2026-09/www.survivorlibrary.com/library/swine.pdf?__raw=1&__dl=1"),
            None
        );
        assert_eq!(
            super::extract_download_filename("http://127.0.0.1:8080/api/pdf?file=03_PDF_KITAP_KUTUPHANESI%2FKizilay.pdf&dl=1"),
            "Kizilay.pdf"
        );
        assert_eq!(
            super::resolve_download_filename("blob:http://127.0.0.1:8080/550e8400-e29b", std::path::Path::new("siginak_saha_paketi.kmz")),
            "siginak_saha_paketi.kmz"
        );
        assert_eq!(
            super::resolve_download_filename("blob:http://127.0.0.1:8080/550e8400-e29b", std::path::Path::new("siginak_atak.cot")),
            "siginak_atak.cot"
        );
    }
}

