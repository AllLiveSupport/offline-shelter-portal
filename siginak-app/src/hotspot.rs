use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[derive(Clone, Serialize, Deserialize)]
pub struct HotspotConfig {
    pub ssid: String,
    pub password: String,
    pub iface: Option<String>,
    pub band: String, // "bg" (2.4 GHz) | "a" (5 GHz)
    pub captive_redirect: bool,
}

impl Default for HotspotConfig {
    fn default() -> Self {
        Self {
            ssid: "SIGINAK-PORTAL".into(),
            password: default_hotspot_password(),
            iface: None,
            band: "bg".into(),
            captive_redirect: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct HotspotStatus {
    pub os: String,
    pub driver_tool: String,
    pub supported: bool,
    pub ap_mode_capable: bool,
    pub interfaces: Vec<String>,
    pub active: bool,
    pub active_ssid: String,
    pub active_ip: Option<String>,
    pub hotspot_url: Option<String>,
    pub wifi_qr_payload: String,
    pub portal_qr_payload: String,
    pub captive_domain: String,
    pub fallback_reason: Option<String>,
    pub troubleshooting_steps: Vec<String>,
    pub simulated: bool,
}

pub fn default_hotspot_password() -> String {
    "Siginak2025".into()
}

pub fn sanitize_ssid(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\r' | '\n' | '\0'))
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return "SIGINAK-PORTAL".into();
    }
    let mut out = String::new();
    for ch in trimmed.chars() {
        if out.len() + ch.len_utf8() > 32 {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "SIGINAK-PORTAL".into()
    } else {
        out
    }
}

pub fn sanitize_wpa_password(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() < 8 || trimmed.len() > 63 {
        return Err("WPA2 Wi-Fi parolası 8 ile 63 karakter arasında olmalıdır.".into());
    }
    if !trimmed.chars().all(|c| c.is_ascii() && !c.is_ascii_control()) {
        return Err("Wi-Fi parolası yalnızca yazdırılabilir ASCII karakterler içermelidir.".into());
    }
    Ok(trimmed.to_string())
}

fn escape_wifi_qr_field(val: &str) -> String {
    let mut out = String::with_capacity(val.len() + 4);
    for ch in val.chars() {
        if matches!(ch, '\\' | ';' | ',' | '"' | ':') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub fn format_wifi_qr(ssid: &str, password: &str) -> String {
    format!(
        "WIFI:T:WPA;S:{};P:{};H:false;;",
        escape_wifi_qr_field(ssid),
        escape_wifi_qr_field(password)
    )
}

fn split_nmcli_escaped(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            fields.push(cur);
            cur = String::new();
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur);
    fields
}

/// Parses `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION dev` into `(device, state, connection)` for Wi-Fi adapters.
pub fn parse_nmcli_wifi_devs(output: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for line in output.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let cols = split_nmcli_escaped(t);
        if cols.len() >= 3 && cols[1].eq_ignore_ascii_case("wifi") && !cols[0].is_empty() {
            let conn = cols.get(3).cloned().unwrap_or_default();
            out.push((cols[0].clone(), cols[2].clone(), conn));
        }
    }
    out
}

pub fn parse_iw_supports_ap(output: &str) -> bool {
    let mut in_modes = false;
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Supported interface modes:") {
            in_modes = true;
            continue;
        }
        if in_modes {
            if !line.starts_with('\t') && !line.starts_with("  ") && trimmed.ends_with(':') {
                in_modes = false;
                continue;
            }
            if trimmed == "* AP" || trimmed == "* AP/VLAN" {
                return true;
            }
        }
    }
    false
}

/// Parses Windows `netsh wlan show drivers` and `netsh wlan show hostednetwork` output (EN + TR).
pub fn parse_netsh_hostednetwork(drivers_out: &str, hosted_out: &str) -> (bool, bool, Option<String>) {
    let mut supported = false;
    for line in drivers_out.lines() {
        let lc = line.to_ascii_lowercase();
        if lc.contains("hosted network supported") || lc.contains("barındırılan ağ destekleniyor") || lc.contains("barindirilan ag destekleniyor") {
            if let Some((_, val)) = line.split_once(':') {
                let v = val.trim().to_ascii_lowercase();
                if v == "yes" || v == "evet" {
                    supported = true;
                }
            }
        }
    }
    let mut active = false;
    let mut active_ssid: Option<String> = None;
    for line in hosted_out.lines() {
        let lc = line.to_ascii_lowercase();
        if (lc.contains("status") || lc.contains("durum")) && line.contains(':') {
            if let Some((_, val)) = line.split_once(':') {
                let v = val.trim().to_ascii_lowercase();
                if v == "started" || v == "başlatıldı" || v == "baslatildi" {
                    active = true;
                }
            }
        }
        if lc.contains("ssid name") || lc.contains("ssid adı") || lc.contains("ssid adi") {
            if let Some((_, val)) = line.split_once(':') {
                let s = val.trim().trim_matches('"').to_string();
                if !s.is_empty() {
                    active_ssid = Some(s);
                }
            }
        }
    }
    (supported, active, active_ssid)
}

fn run_quiet(bin: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd.output()
}

pub fn default_troubleshooting_steps(os: &str, lang: &str) -> Vec<String> {
    let en = lang.eq_ignore_ascii_case("en");
    if os == "windows" {
        if en {
            vec![
                "1. Many modern Windows 10/11 Wi-Fi 6 cards disable legacy `netsh hostednetwork`. Open Windows Settings -> Network & internet -> Mobile hotspot and toggle it ON.".into(),
                "2. Keep 'LAN Access' enabled in SIĞINAK PORTAL, then scan the Portal QR code below from any phone connected to your Mobile Hotspot.".into(),
                "3. Alternative zero-driver fallback: turn ON USB Tethering or Wi-Fi Hotspot on your phone, connect this PC to it, and share the Portal LAN IP.".into(),
                "4. If Windows Firewall blocks inbound LAN access, allow TCP ports 8080 & 8443 for Private networks.".into(),
            ]
        } else {
            vec![
                "1. Yeni nesil Windows 10/11 Wi-Fi 6 kartlarında eski `netsh hostednetwork` sürücü tarafından kapatılmıştır. Başlat > Ayarlar > Ağ ve İnternet > Mobil Etkin Nokta (Mobile Hotspot) anahtarını açın.".into(),
                "2. Mobil Etkin Nokta açıldığında aşağıdaki 'Portala Bağlan QR' kodunu telefonunuzdan okutun (SIĞINAK LAN sunucusu otomatik açık tutulur).".into(),
                "3. Sürücüsüz acil yedek: Bir telefonun kendi Wi-Fi Hotspot'unu veya USB İnternet Paylaşımı'nı açıp bilgisayarı bağlayın; diğer tüm telefonlar LAN QR ile portala girer.".into(),
                "4. Telefon bağlanıp sayfa yüklenmezse Windows Defender Güvenlik Duvarında 8080/8443 TCP portlarına 'Özel Ağ' izni verin.".into(),
            ]
        }
    } else if en {
        vec![
            "1. Ensure a Wi-Fi adapter is present and not blocked by hardware switch or rfkill (`rfkill unblock wifi`).".into(),
            "2. Check NetworkManager permissions (`nmcli device wifi hotspot`) or open System Settings -> Wi-Fi -> Turn On Wi-Fi Hotspot manually.".into(),
            "3. Zero-driver field fallback: enable Wi-Fi Hotspot or USB Tethering on one phone/router, connect this PC to it, and scan the Portal LAN QR code.".into(),
            "4. For captive redirect (`siginak.lan`), ensure firewalld/ufw allows TCP 8080, TCP 8443, and DHCP/DNS ports 67 & 53 on the hotspot interface.".into(),
        ]
    } else {
        vec![
            "1. Kablosuz ağ kartının donanımsal olarak kapalı olmadığından emin olun (gerekirse terminalde `rfkill unblock wifi`).".into(),
            "2. NetworkManager yetki (Polkit) hatası alırsanız Sistem Ayarları > Wi-Fi > 'Wi-Fi Erişim Noktası' menüsünden manuel başlatın; SIĞINAK Portal LAN sunucusu hazırdır.".into(),
            "3. Sıfır sürücülü acil yedek: Herhangi bir telefonun Hotspot'unu (veya USB Tethering) açıp bu bilgisayarı ona bağlayın; diğer telefonlar Portal LAN QR koduyla internetsiz girebilir.".into(),
            "4. Güvenlik duvarı (UFW/Firewalld) etkinse yerel Wi-Fi arayüzünde 8080/8443 TCP bağlantısına izin verin (`siginak.lan` / Gateway IP erişimi için).".into(),
        ]
    }
}

pub fn probe_hotspot_status(
    cfg: &HotspotConfig,
    lan_ip: &str,
    http_port: u16,
    https_port: u16,
    lan_enabled: bool,
    sim_active: Option<bool>,
    lang: &str,
) -> HotspotStatus {
    let ssid = sanitize_ssid(&cfg.ssid);
    let pass = sanitize_wpa_password(&cfg.password).unwrap_or_else(|_| default_hotspot_password());
    let wifi_qr = format_wifi_qr(&ssid, &pass);

    if let Some(sim) = sim_active {
        let gw = if sim { "10.42.0.1".to_string() } else { lan_ip.to_string() };
        let url = format!("http://{}:{}", gw, http_port);
        return HotspotStatus {
            os: std::env::consts::OS.to_string(),
            driver_tool: if cfg!(windows) { "netsh" } else { "nmcli" }.into(),
            supported: true,
            ap_mode_capable: true,
            interfaces: vec!["wlan0-sim".into()],
            active: sim,
            active_ssid: if sim { ssid } else { String::new() },
            active_ip: if sim { Some(gw.clone()) } else { None },
            hotspot_url: Some(url.clone()),
            wifi_qr_payload: wifi_qr,
            portal_qr_payload: url,
            captive_domain: "siginak.lan".into(),
            fallback_reason: None,
            troubleshooting_steps: default_troubleshooting_steps(std::env::consts::OS, lang),
            simulated: true,
        };
    }

    #[cfg(target_os = "windows")]
    {
        let drv = run_quiet("netsh", &["wlan", "show", "drivers"])
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let hosted = run_quiet("netsh", &["wlan", "show", "hostednetwork"])
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let (ap_sup, active, act_ssid) = parse_netsh_hostednetwork(&drv, &hosted);
        let has_wlan = !drv.trim().is_empty();
        let eff_ip = if lan_ip == "127.0.0.1" { "192.168.137.1" } else { lan_ip };
        let portal_url = if lan_enabled {
            format!("https://{}:{}", eff_ip, https_port)
        } else {
            format!("http://{}:{}", eff_ip, http_port)
        };
        HotspotStatus {
            os: "windows".into(),
            driver_tool: if ap_sup { "netsh".into() } else { "win_mobile_hotspot_manual".into() },
            supported: has_wlan,
            ap_mode_capable: ap_sup,
            interfaces: if has_wlan { vec!["Wi-Fi".into()] } else { Vec::new() },
            active,
            active_ssid: act_ssid.unwrap_or_else(|| if active { ssid.clone() } else { String::new() }),
            active_ip: if active { Some(eff_ip.to_string()) } else { None },
            hotspot_url: Some(portal_url.clone()),
            wifi_qr_payload: wifi_qr,
            portal_qr_payload: portal_url,
            captive_domain: "siginak.lan".into(),
            fallback_reason: if has_wlan && !ap_sup {
                Some("Bu Wi-Fi sürücüsü eski `netsh hostednetwork` AP modunu kapatmış; Windows Ayarlar > Mobil Etkin Nokta'yı kullanın.".into())
            } else if !has_wlan {
                Some("Wi-Fi adaptörü bulunamadı.".into())
            } else {
                None
            },
            troubleshooting_steps: default_troubleshooting_steps("windows", lang),
            simulated: false,
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (https_port, lan_enabled);
        let nm_out = run_quiet("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev"])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let (driver_tool, wifi_devs) = match nm_out {
            Some(ref s) => ("nmcli".to_string(), parse_nmcli_wifi_devs(s)),
            None => ("none".to_string(), Vec::new()),
        };
        let interfaces: Vec<String> = wifi_devs.iter().map(|d| d.0.clone()).collect();
        let iw_ap = run_quiet("iw", &["list"])
            .ok()
            .map(|o| parse_iw_supports_ap(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or(false);
        let mut active = false;
        let mut active_ssid = String::new();
        let mut active_ip: Option<String> = None;

        for (dev, _state, conn) in &wifi_devs {
            if !conn.is_empty() && conn != "--" {
                let mode = run_quiet("nmcli", &["-g", "802-11-wireless.mode", "con", "show", conn])
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();
                if mode == "ap" {
                    active = true;
                    active_ssid = run_quiet("nmcli", &["-g", "802-11-wireless.ssid", "con", "show", conn])
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| ssid.clone());
                    let ip_raw = run_quiet("nmcli", &["-g", "IP4.ADDRESS", "dev", "show", dev])
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        .unwrap_or_default();
                    let parsed_ip = ip_raw.lines().next().unwrap_or("").split('/').next().unwrap_or("").trim();
                    if !parsed_ip.is_empty() {
                        active_ip = Some(parsed_ip.to_string());
                    }
                    break;
                }
            }
        }
        let target_ip = active_ip
            .clone()
            .unwrap_or_else(|| if lan_ip != "127.0.0.1" { lan_ip.to_string() } else { "10.42.0.1".into() });
        let url = format!("http://{}:{}", target_ip, http_port);
        let supported = driver_tool == "nmcli" && !interfaces.is_empty();
        let ap_mode_capable = iw_ap || supported;
        HotspotStatus {
            os: "linux".into(),
            driver_tool,
            supported,
            ap_mode_capable,
            interfaces: interfaces.clone(),
            active,
            active_ssid,
            active_ip,
            hotspot_url: Some(url.clone()),
            wifi_qr_payload: wifi_qr,
            portal_qr_payload: url,
            captive_domain: "siginak.lan".into(),
            fallback_reason: if interfaces.is_empty() {
                Some("Kullanılabilir Wi-Fi adaptörü algılanamadı.".into())
            } else if !iw_ap && !supported {
                Some("Wi-Fi sürücüsü AP (Erişim Noktası) modunu desteklemiyor veya NetworkManager yok.".into())
            } else {
                None
            },
            troubleshooting_steps: default_troubleshooting_steps("linux", lang),
            simulated: false,
        }
    }
}

pub fn start_system_hotspot(
    cfg: &HotspotConfig,
    lan_ip: &str,
    http_port: u16,
    https_port: u16,
    simulate: bool,
    lang: &str,
) -> Result<HotspotStatus, (String, HotspotStatus)> {
    let ssid = sanitize_ssid(&cfg.ssid);
    let pass = sanitize_wpa_password(&cfg.password)
        .map_err(|e| (e.clone(), probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang)))?;

    if simulate {
        let mut st = probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, Some(true), lang);
        st.active_ssid = ssid;
        return Ok(st);
    }

    #[cfg(target_os = "windows")]
    {
        let _ = run_quiet("netsh", &["wlan", "set", "hostednetwork", "mode=allow", &format!("ssid={ssid}"), &format!("key={pass}")]);
        let start_res = run_quiet("netsh", &["wlan", "start", "hostednetwork"]);
        match start_res {
            Ok(out) if out.status.success() => {
                Ok(probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang))
            }
            Ok(out) => {
                let err_txt = format!(
                    "{} {}",
                    String::from_utf8_lossy(&out.stdout).trim(),
                    String::from_utf8_lossy(&out.stderr).trim()
                )
                .trim()
                .to_string();
                let mut st = probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang);
                let msg = if err_txt.is_empty() {
                    "Windows HostedNetwork başlatılamadı (Yönetici izni veya Mobil Etkin Nokta gerekli).".to_string()
                } else {
                    err_txt
                };
                st.fallback_reason = Some(msg.clone());
                Err((msg, st))
            }
            Err(e) => {
                let st = probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang);
                Err((e.to_string(), st))
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let st_before = probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang);
        let iface_opt = cfg
            .iface
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| st_before.interfaces.first().map(|s| s.as_str()));
        let mut args: Vec<&str> = vec!["device", "wifi", "hotspot"];
        if let Some(ifc) = iface_opt {
            args.push("ifname");
            args.push(ifc);
        }
        let band_arg = if cfg.band == "a" { "a" } else { "bg" };
        args.push("band");
        args.push(band_arg);
        args.push("ssid");
        args.push(&ssid);
        args.push("password");
        args.push(&pass);

        match run_quiet("nmcli", &args) {
            Ok(out) if out.status.success() => {
                Ok(probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang))
            }
            Ok(out) => {
                let err_txt = format!(
                    "{} {}",
                    String::from_utf8_lossy(&out.stderr).trim(),
                    String::from_utf8_lossy(&out.stdout).trim()
                )
                .trim()
                .to_string();
                let mut st = probe_hotspot_status(cfg, lan_ip, http_port, https_port, true, None, lang);
                let msg = if err_txt.is_empty() {
                    "nmcli Wi-Fi Hotspot başlatılamadı".into()
                } else {
                    err_txt
                };
                st.fallback_reason = Some(msg.clone());
                Err((msg, st))
            }
            Err(e) => {
                let mut st = st_before;
                st.fallback_reason = Some(e.to_string());
                Err((e.to_string(), st))
            }
        }
    }
}

pub fn stop_system_hotspot(cfg: &HotspotConfig, lan_ip: &str, http_port: u16, https_port: u16, lan_enabled: bool, lang: &str) -> HotspotStatus {
    #[cfg(target_os = "windows")]
    {
        let _ = run_quiet("netsh", &["wlan", "stop", "hostednetwork"]);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let nm_out = run_quiet("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev"])
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        for (_dev, _st, conn) in parse_nmcli_wifi_devs(&nm_out) {
            if !conn.is_empty() && conn != "--" {
                let mode = run_quiet("nmcli", &["-g", "802-11-wireless.mode", "con", "show", &conn])
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();
                if mode == "ap" {
                    let _ = run_quiet("nmcli", &["connection", "down", &conn]);
                }
            }
        }
        let _ = run_quiet("nmcli", &["connection", "down", "Hotspot"]);
    }
    probe_hotspot_status(cfg, lan_ip, http_port, https_port, lan_enabled, None, lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph1_t01_ssid_password_and_wifi_qr_sanitization() {
        assert_eq!(sanitize_ssid("  \n\r"), "SIGINAK-PORTAL");
        assert_eq!(sanitize_ssid("ACIL;YAYIN"), "ACIL;YAYIN");
        assert_eq!(sanitize_ssid(&"A".repeat(45)).len(), 32);

        assert!(sanitize_wpa_password("short").is_err());
        assert!(sanitize_wpa_password("parola123").is_ok());

        let qr = format_wifi_qr("SIGINAK:1", "pass;word\\x");
        assert_eq!(qr, "WIFI:T:WPA;S:SIGINAK\\:1;P:pass\\;word\\\\x;H:false;;");
    }

    #[test]
    fn ph1_t01_nmcli_iw_and_netsh_parsers_handle_en_and_tr() {
        let nm = "wlan0:wifi:connected:Hotspot\neth0:ethernet:connected:Wired\\:1\nwlp2s0:wifi:disconnected:--\n";
        let devs = parse_nmcli_wifi_devs(nm);
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0], ("wlan0".into(), "connected".into(), "Hotspot".into()));
        assert_eq!(devs[1], ("wlp2s0".into(), "disconnected".into(), "--".into()));

        let iw = "\tSupported interface modes:\n\t\t * managed\n\t\t * AP\n\t\t * monitor\n";
        assert!(parse_iw_supports_ap(iw));
        assert!(!parse_iw_supports_ap("\tSupported interface modes:\n\t\t * managed\n"));

        let win_drv_tr = "    Barındırılan ağ destekleniyor  : Evet\n";
        let win_host_tr = "    SSID adı                       : \"SIGINAK-PORTAL\"\n    Durum                          : Başlatıldı\n";
        let (sup, act, ssid) = parse_netsh_hostednetwork(win_drv_tr, win_host_tr);
        assert!(sup);
        assert!(act);
        assert_eq!(ssid.as_deref(), Some("SIGINAK-PORTAL"));

        let win_drv_no = "    Hosted network supported  : No\n";
        let (sup2, act2, _) = parse_netsh_hostednetwork(win_drv_no, "");
        assert!(!sup2);
        assert!(!act2);
    }
}

