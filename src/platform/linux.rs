use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;

use crate::config::prefix_dir;
use crate::platform::ProtonInstall;

const LAUNCHER_IDENTITY_ENV: &[&str] = &[
    "BAMF_DESKTOP_FILE_HINT",
    "DESKTOP_STARTUP_ID",
    "GIO_LAUNCHED_DESKTOP_FILE",
    "GIO_LAUNCHED_DESKTOP_FILE_PID",
    "XDG_ACTIVATION_TOKEN",
    "APPIMAGE",
    "APPDIR",
    "OWD",
    "ARGV0",
    "APPIMAGE_EXTRACT_AND_RUN",
    "APPIMAGE_SILENT_MESSAGE",
];

fn steam_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let flatpak = home.join(".var/app/com.valvesoftware.Steam");
    vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        flatpak.join(".local/share/Steam"),
        flatpak.join("data/Steam"),
    ]
}

fn existing_steam_roots() -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for root in steam_roots() {
        if let Ok(real) = std::fs::canonicalize(&root)
            && seen.insert(real.clone())
        {
            out.push(real);
        }
    }
    out
}

pub const WINE_CACHYOS_BIN: &str = "/opt/wine-cachyos/bin/wine";

pub fn has_wine_cachyos() -> bool {
    Path::new(WINE_CACHYOS_BIN).is_file()
}

fn is_proton_dir(dir: &Path) -> bool {
    dir.join("proton").is_file()
}

fn scan_proton_dir(dir: &Path, only_proton_prefix: bool) -> Vec<ProtonInstall> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if only_proton_prefix && !name.to_ascii_lowercase().starts_with("proton") {
            continue;
        }
        let path = entry.path();
        if is_proton_dir(&path) {
            let real = std::fs::canonicalize(&path).unwrap_or(path);
            found.push(ProtonInstall { name, path: real });
        }
    }
    found
}

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    while let (Some(&ca), Some(&cb)) = (ia.peek(), ib.peek()) {
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let mut na = 0u64;
            while let Some(&c) = ia.peek() {
                if let Some(d) = c.to_digit(10) {
                    na = na.saturating_mul(10).saturating_add(d as u64);
                    ia.next();
                } else {
                    break;
                }
            }
            let mut nb = 0u64;
            while let Some(&c) = ib.peek() {
                if let Some(d) = c.to_digit(10) {
                    nb = nb.saturating_mul(10).saturating_add(d as u64);
                    ib.next();
                } else {
                    break;
                }
            }
            if na != nb {
                return na.cmp(&nb);
            }
        } else {
            let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
            ia.next();
            ib.next();
        }
    }
    ia.peek().is_some().cmp(&ib.peek().is_some())
}

pub fn list_proton_versions() -> Vec<ProtonInstall> {
    let mut by_path: BTreeMap<PathBuf, ProtonInstall> = BTreeMap::new();
    for root in existing_steam_roots() {
        for install in scan_proton_dir(&root.join("steamapps/common"), true)
            .into_iter()
            .chain(scan_proton_dir(&root.join("compatibilitytools.d"), false))
        {
            by_path.entry(install.path.clone()).or_insert(install);
        }
    }
    let mut list: Vec<_> = by_path.into_values().collect();
    list.sort_by(|a, b| natural_cmp(&b.name, &a.name));
    list
}

fn which(bin: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file())
}

pub fn has_umu_run() -> bool {
    which("umu-run")
}

pub fn has_system_wine() -> bool {
    which("wine")
}

async fn systemd_run_available() -> bool {
    if !which("systemd-run") {
        return false;
    }
    Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn is_game_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid_str = name.to_string_lossy();
        if !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let cmdline_path = entry.path().join("cmdline");
        if let Ok(raw) = std::fs::read(&cmdline_path) {
            let text = String::from_utf8_lossy(&raw).to_ascii_lowercase();
            if text.contains("wow.exe")
                || text.contains("vanillafixes.exe")
                || text.contains("octoloader.exe")
            {
                return true;
            }
        }
    }
    false
}

pub async fn launch_game(
    client_dir: &Path,
    exe_name: &str,
    use_proton: bool,
    proton_path: Option<&Path>,
    proton_wayland: bool,
    proton_wow64: bool,
    launch_args: &str,
) -> Result<()> {
    let exe_path = client_dir.join(exe_name);
    if !exe_path.is_file() {
        bail!("{exe_name} not found at {}", exe_path.display());
    }

    let selected_proton = proton_path.map(PathBuf::from).filter(|p| is_proton_dir(p));

    let (program, mut args, mut extra_env): (PathBuf, Vec<String>, Vec<(String, String)>) =
        if use_proton {
            if which("umu-run") {
                let (proton_env, pfx_kind) = match selected_proton {
                    Some(ref dir) => (dir.to_string_lossy().to_string(), "proton"),
                    None => ("GE-Proton".to_string(), "umu"),
                };
                let wine_prefix = prefix_dir(pfx_kind)?;
                std::fs::create_dir_all(&wine_prefix)?;

                tracing::info!(
                    "Using umu-run (PROTONPATH={}, WINEPREFIX={})",
                    proton_env,
                    wine_prefix.display()
                );

                (
                    PathBuf::from("umu-run"),
                    vec![exe_path.to_string_lossy().to_string()],
                    vec![
                        ("PROTONPATH".to_string(), proton_env),
                        (
                            "WINEPREFIX".to_string(),
                            wine_prefix.to_string_lossy().to_string(),
                        ),
                        ("GAMEID".to_string(), "umu-0".to_string()),
                        (
                            "WINEDLLOVERRIDES".to_string(),
                            "d3d9=n,b;dxgi=n,b".to_string(),
                        ),
                    ],
                )
            } else {
                let chosen_proton = selected_proton
                .or_else(|| list_proton_versions().into_iter().next().map(|p| p.path))
                .context("Neither `umu-run` nor any Steam Proton build was found. Install `umu-launcher` or Steam Proton.")?;

                let compat_dir = prefix_dir("proton")?;
                std::fs::create_dir_all(&compat_dir)?;

                let steam_client = existing_steam_roots()
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| {
                        chosen_proton
                            .parent()
                            .unwrap_or(Path::new("/"))
                            .to_path_buf()
                    });

                tracing::info!(
                    "umu-run not found; falling back to Steam proton at {} (compat={})",
                    chosen_proton.display(),
                    compat_dir.display()
                );

                (
                    chosen_proton.join("proton"),
                    vec!["run".to_string(), exe_path.to_string_lossy().to_string()],
                    vec![
                        (
                            "STEAM_COMPAT_DATA_PATH".to_string(),
                            compat_dir.to_string_lossy().to_string(),
                        ),
                        (
                            "STEAM_COMPAT_CLIENT_INSTALL_PATH".to_string(),
                            steam_client.to_string_lossy().to_string(),
                        ),
                        (
                            "WINEDLLOVERRIDES".to_string(),
                            "d3d9=n,b;dxgi=n,b".to_string(),
                        ),
                    ],
                )
            }
        } else if proton_path == Some(Path::new(WINE_CACHYOS_BIN)) {
            if !has_wine_cachyos() {
                bail!("wine-cachyOS not found at {WINE_CACHYOS_BIN}");
            }
            let wine_prefix = prefix_dir("wine-cachyos")?;
            std::fs::create_dir_all(&wine_prefix)?;
            tracing::info!("Using wine-cachyOS (WINEPREFIX={})", wine_prefix.display());
            (
                PathBuf::from(WINE_CACHYOS_BIN),
                vec![exe_path.to_string_lossy().to_string()],
                vec![
                    (
                        "WINEPREFIX".to_string(),
                        wine_prefix.to_string_lossy().to_string(),
                    ),
                    (
                        "WINEDLLOVERRIDES".to_string(),
                        "d3d9=n,b;dxgi=n,b".to_string(),
                    ),
                ],
            )
        } else {
            if !which("wine") {
                bail!("`wine` is not installed on PATH");
            }
            let wine_prefix = prefix_dir("wine")?;
            std::fs::create_dir_all(&wine_prefix)?;
            tracing::info!("Using system wine (WINEPREFIX={})", wine_prefix.display());
            (
                PathBuf::from("wine"),
                vec![exe_path.to_string_lossy().to_string()],
                vec![
                    (
                        "WINEPREFIX".to_string(),
                        wine_prefix.to_string_lossy().to_string(),
                    ),
                    (
                        "WINEDLLOVERRIDES".to_string(),
                        "d3d9=n,b;dxgi=n,b".to_string(),
                    ),
                ],
            )
        };

    let mut cmd = if systemd_run_available().await {
        let unit = format!("octolauncher-game-{}", std::process::id());
        let mut c = Command::new("systemd-run");
        c.args([
            "--user",
            "--scope",
            "--quiet",
            "--collect",
            &format!("--unit={unit}"),
        ]);
        c.arg(&program);
        c.args(&args);
        c
    } else if which("setsid") {
        let mut c = Command::new("setsid");
        c.arg("--fork").arg(&program);
        c.args(&args);
        c
    } else {
        let mut c = Command::new(&program);
        c.args(&args);
        c
    };

    for key in LAUNCHER_IDENTITY_ENV {
        cmd.env_remove(key);
    }
    if use_proton {
        extra_env.push((
            "PROTON_ENABLE_WAYLAND".to_string(),
            if proton_wayland { "1" } else { "0" }.to_string(),
        ));
        if proton_wow64 {
            extra_env.push(("PROTON_USE_WOW64".to_string(), "1".to_string()));
        }
    }
    for token in launch_args
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some((k, v)) = token.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("WINEDLLOVERRIDES")
                && let Some((_, existing)) = extra_env
                    .iter_mut()
                    .find(|(ek, _)| ek == "WINEDLLOVERRIDES")
            {
                existing.push(';');
                existing.push_str(val);
                continue;
            }
            extra_env.push((key.to_string(), val.to_string()));
        } else {
            args.push(token.to_string());
        }
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }

    cmd.current_dir(client_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    tracing::info!("Launching game: {} {:?}", program.display(), args);
    cmd.spawn().context("Failed to spawn game process")?;
    Ok(())
}

pub fn detect_system_dark() -> bool {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return true;
    };
    if let Ok(raw) = std::fs::read_to_string(
        home.join(".config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark"),
    ) {
        if raw.trim() == "false" {
            return false;
        }
        if raw.trim() == "true" {
            return true;
        }
    }
    if let Ok(raw) = std::fs::read_to_string(home.join(".config/kdeglobals")) {
        for line in raw.lines() {
            if let Some(val) = line.strip_prefix("ColorScheme=")
                && val.to_ascii_lowercase().contains("light")
            {
                return false;
            }
        }
    }
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        if s.contains("prefer-light") || s.contains("default") {
            return false;
        }
        if s.contains("prefer-dark") {
            return true;
        }
    }
    true
}

fn parse_hex_rgb(raw: &str) -> Option<(f32, f32, f32)> {
    let hex = raw.trim().trim_matches('"').trim_start_matches('#');
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
    Some((r, g, b))
}

fn portal_accent_color() -> Option<(f32, f32, f32)> {
    let conn = zbus::blocking::Connection::session().ok()?;
    let reply = conn
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "accent-color"),
        )
        .ok()?;
    let val: zbus::zvariant::OwnedValue = reply.body().deserialize().ok()?;
    let (r, g, b): (f64, f64, f64) = val.try_into().ok()?;
    if (0.0..=1.0).contains(&r) && (0.0..=1.0).contains(&g) && (0.0..=1.0).contains(&b) {
        Some((r as f32, g as f32, b as f32))
    } else {
        None
    }
}

fn cosmic_accent_color(home: &Path) -> Option<(f32, f32, f32)> {
    let dark = detect_system_dark();
    let v2_order = if dark {
        [
            ".config/cosmic/com.system76.CosmicTheme.Dark/v2/accent",
            ".config/cosmic/com.system76.CosmicTheme.Light/v2/accent",
        ]
    } else {
        [
            ".config/cosmic/com.system76.CosmicTheme.Light/v2/accent",
            ".config/cosmic/com.system76.CosmicTheme.Dark/v2/accent",
        ]
    };
    for sub in v2_order {
        if let Ok(raw) = std::fs::read_to_string(home.join(sub)) {
            for line in raw.lines() {
                if let Some(val) = line.trim().strip_prefix("base:")
                    && let Some(rgb) = parse_hex_rgb(val.trim().trim_end_matches(','))
                {
                    return Some(rgb);
                }
            }
        }
    }

    let v1_order = if dark {
        [
            ".config/cosmic/com.system76.CosmicTheme.Dark/v1/accent",
            ".config/cosmic/com.system76.CosmicTheme.Light/v1/accent",
        ]
    } else {
        [
            ".config/cosmic/com.system76.CosmicTheme.Light/v1/accent",
            ".config/cosmic/com.system76.CosmicTheme.Dark/v1/accent",
        ]
    };
    for sub in v1_order {
        if let Ok(raw) = std::fs::read_to_string(home.join(sub)) {
            let (mut r, mut g, mut b) = (None, None, None);
            for line in raw.lines() {
                let t = line.trim().trim_end_matches(',');
                if let Some(v) = t.strip_prefix("red:") {
                    r = v.trim().parse::<f32>().ok();
                } else if let Some(v) = t.strip_prefix("green:") {
                    g = v.trim().parse::<f32>().ok();
                } else if let Some(v) = t.strip_prefix("blue:") {
                    b = v.trim().parse::<f32>().ok();
                }
            }
            if let (Some(r), Some(g), Some(b)) = (r, g, b) {
                return Some((r, g, b));
            }
        }
    }
    None
}

fn kde_accent_color(home: &Path) -> Option<(f32, f32, f32)> {
    let raw = std::fs::read_to_string(home.join(".config/kdeglobals")).ok()?;
    for line in raw.lines() {
        if let Some(rgb) = line.strip_prefix("AccentColor=") {
            let parts: Vec<f32> = rgb
                .split(',')
                .filter_map(|p| p.trim().parse::<f32>().ok())
                .collect();
            if parts.len() == 3 {
                return Some((parts[0] / 255.0, parts[1] / 255.0, parts[2] / 255.0));
            }
        }
    }
    None
}

fn gnome_accent_color() -> Option<(f32, f32, f32)> {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "accent-color"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_matches('\'')
        .to_ascii_lowercase();
    let hex = match name.as_str() {
        "blue" => "#3584e4",
        "teal" => "#2190a4",
        "green" => "#3a944a",
        "yellow" => "#c88800",
        "orange" => "#ed5b00",
        "red" => "#e62d42",
        "pink" => "#d56199",
        "purple" => "#9141ac",
        "slate" => "#6f8396",
        _ => return None,
    };
    parse_hex_rgb(hex)
}

pub fn detect_system_accent() -> Option<(f32, f32, f32)> {
    // 1. XDG Desktop Portal (standard across COSMIC, GNOME 47+, KDE Plasma 6+, etc.)
    if let Some(rgb) = portal_accent_color() {
        return Some(rgb);
    }

    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_uppercase();

    // 2. Desktop-specific local config fallbacks
    if desktop.contains("KDE") {
        return kde_accent_color(&home).or_else(|| cosmic_accent_color(&home));
    }
    if desktop.contains("GNOME") {
        return gnome_accent_color();
    }

    cosmic_accent_color(&home)
        .or_else(|| kde_accent_color(&home))
        .or_else(gnome_accent_color)
}

fn desktop_file_path() -> anyhow::Result<PathBuf> {
    let base = directories::BaseDirs::new()
        .context("Could not resolve XDG data directory for desktop entry")?;
    Ok(base
        .data_dir()
        .join("applications")
        .join("octolauncher.desktop"))
}

fn icon_cache_dir() -> anyhow::Result<PathBuf> {
    Ok(crate::config::app_config_dir()?.join("icons"))
}

fn refresh_desktop_caches(apps_dir: Option<&Path>) {
    let apps = apps_dir.map(Path::to_path_buf);
    std::thread::spawn(move || {
        if let Some(dir) = apps {
            let _ = std::process::Command::new("update-desktop-database")
                .arg(&dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        // Rebuild KDE's sycoca cache so Kickoff/Kicker picks up updated Icon= paths immediately.
        if which("kbuildsycoca6") {
            let _ = std::process::Command::new("kbuildsycoca6")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        } else if which("kbuildsycoca5") {
            let _ = std::process::Command::new("kbuildsycoca5")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    });
}

fn write_desktop_file(icon_path: &Path) -> anyhow::Result<()> {
    let desktop_path = desktop_file_path()?;
    if let Some(parent) = desktop_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let exe_path = crate::core::self_update::current_binary_path()?;
    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=OctoWoW Launcher\n\
         Comment=Native launcher for OctoWoW\n\
         Exec=\"{}\"\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Game;\n\
         StartupWMClass=octolauncher\n",
        exe_path.display(),
        icon_path.display(),
    );
    let tmp = desktop_path.with_extension("desktop.tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, &desktop_path)?;
    refresh_desktop_caches(desktop_path.parent());
    Ok(())
}

pub fn is_desktop_entry_installed() -> bool {
    desktop_file_path().is_ok_and(|p| p.is_file())
}

pub fn sync_desktop_icon(rgba: &[u8], size: u32) -> anyhow::Result<PathBuf> {
    let icons_dir = icon_cache_dir()?;
    std::fs::create_dir_all(&icons_dir)?;
    let png = super::encode_png_rgba(rgba, size)?;
    let icon_path = icons_dir.join("octolauncher.png");
    let tmp = icons_dir.join("octolauncher.png.tmp");
    std::fs::write(&tmp, &png)?;
    std::fs::rename(&tmp, &icon_path)?;
    Ok(icon_path)
}

pub fn install_desktop_entry(rgba: &[u8], size: u32) -> anyhow::Result<()> {
    let icon_path = sync_desktop_icon(rgba, size)?;
    write_desktop_file(&icon_path)
}

pub fn remove_desktop_entry() -> anyhow::Result<()> {
    if let Ok(path) = desktop_file_path()
        && path.is_file()
    {
        let parent = path.parent().map(Path::to_path_buf);
        std::fs::remove_file(&path)?;
        refresh_desktop_caches(parent.as_deref());
    }
    if let Ok(icons_dir) = icon_cache_dir()
        && icons_dir.is_dir()
    {
        let _ = std::fs::remove_dir_all(&icons_dir);
    }
    Ok(())
}

pub fn refresh_desktop_entry_if_moved<F>(render_icon: F, size: u32) -> anyhow::Result<bool>
where
    F: FnOnce() -> Vec<u8>,
{
    let desktop_path = desktop_file_path()?;
    if !desktop_path.is_file() {
        return Ok(false);
    }
    let exe_path = crate::core::self_update::current_binary_path()?;
    let expected_exec = format!("Exec=\"{}\"", exe_path.display());
    let mut exec_ok = false;
    let mut existing_icon_path: Option<PathBuf> = None;
    if let Ok(raw) = std::fs::read_to_string(&desktop_path) {
        exec_ok = raw.lines().any(|l| l.trim() == expected_exec);
        existing_icon_path = raw
            .lines()
            .find_map(|l| l.trim().strip_prefix("Icon="))
            .map(PathBuf::from)
            .filter(|p| p.is_file());
    }
    let rgba = render_icon();
    if exec_ok
        && let Some(ref icon_path) = existing_icon_path
        && let Ok(new_png) = super::encode_png_rgba(&rgba, size)
        && std::fs::read(icon_path).ok().as_deref() == Some(new_png.as_slice())
    {
        return Ok(false);
    }
    install_desktop_entry(&rgba, size)?;
    Ok(true)
}
