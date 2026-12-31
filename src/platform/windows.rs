use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn is_game_running() -> bool {
    let Ok(out) = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    text.contains("\"wow.exe\"")
        || text.contains("\"vanillafixes.exe\"")
        || text.contains("\"vanillaloader.exe\"")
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
    launch_game_with_args(
        client_dir,
        exe_name,
        use_proton,
        proton_path,
        proton_wayland,
        proton_wow64,
        launch_args,
        &[],
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn launch_game_with_args(
    client_dir: &Path,
    exe_name: &str,
    _use_proton: bool,
    _proton_path: Option<&Path>,
    _proton_wayland: bool,
    _proton_wow64: bool,
    launch_args: &str,
    extra_exe_args: &[String],
) -> Result<()> {
    let exe_path = client_dir.join(exe_name);
    if !exe_path.is_file() {
        bail!("{exe_name} not found at {}", exe_path.display());
    }
    let mut cmd = Command::new(&exe_path);
    for token in launch_args
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some((k, v)) = token.split_once('=') {
            cmd.env(k.trim(), v.trim());
        } else {
            cmd.arg(token);
        }
    }
    cmd.args(extra_exe_args);
    if exe_name.eq_ignore_ascii_case("svptr-install.exe") {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.current_dir(client_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Failed to spawn WoW.exe")?;
    Ok(())
}

fn desktop_icon_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::config::app_config_dir()?.join("icon.ico"))
}

fn shortcut_paths() -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        paths.push(
            std::path::PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("OctoWoW Launcher.lnk"),
        );
    }
    if let Some(user_dirs) = directories::UserDirs::new()
        && let Some(desktop) = user_dirs.desktop_dir()
    {
        paths.push(desktop.join("OctoWoW Launcher.lnk"));
    }
    paths
}

pub fn is_desktop_entry_installed() -> bool {
    shortcut_paths().into_iter().any(|p| p.is_file())
}

pub fn sync_desktop_icon(rgba: &[u8], size: u32) -> anyhow::Result<std::path::PathBuf> {
    let icon_path = desktop_icon_path()?;
    if let Some(parent) = icon_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let png = super::encode_png_rgba(rgba, size)?;
    let dim_byte: u8 = if size >= 256 { 0 } else { size as u8 };
    let png_len = u32::try_from(png.len()).context("PNG icon too large for ICO")?;
    let reserved = 0u16;
    let resource_type_ico = 1u16;
    let image_count = 1u16;
    let color_count = 0u8;
    let entry_reserved = 0u8;
    let color_planes = 1u16;
    let bits_per_pixel = 32u16;
    let header_size = 22u32;

    let mut ico = Vec::with_capacity(header_size as usize + png.len());
    ico.extend_from_slice(&reserved.to_le_bytes());
    ico.extend_from_slice(&resource_type_ico.to_le_bytes());
    ico.extend_from_slice(&image_count.to_le_bytes());
    ico.push(dim_byte);
    ico.push(dim_byte);
    ico.push(color_count);
    ico.push(entry_reserved);
    ico.extend_from_slice(&color_planes.to_le_bytes());
    ico.extend_from_slice(&bits_per_pixel.to_le_bytes());
    ico.extend_from_slice(&png_len.to_le_bytes());
    ico.extend_from_slice(&header_size.to_le_bytes());
    ico.extend_from_slice(&png);

    let tmp = icon_path.with_extension("ico.tmp");
    std::fs::write(&tmp, ico)?;
    std::fs::rename(&tmp, &icon_path)?;
    Ok(icon_path)
}

fn create_windows_lnk(lnk_path: &Path, target_exe: &Path, icon_path: &Path) -> anyhow::Result<()> {
    if let Some(parent) = lnk_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let work_dir = target_exe.parent().unwrap_or(Path::new("."));
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{},0'; \
         $s.Description = 'Native launcher for OctoWoW'; \
         $s.Save()",
        esc(lnk_path),
        esc(target_exe),
        esc(work_dir),
        esc(icon_path),
    );
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .context("Failed to run PowerShell to create shortcut")?;
    if !status.success() {
        anyhow::bail!("PowerShell shortcut creation exited with {status}");
    }
    Ok(())
}

fn shortcut_exe_stamp_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::config::app_config_dir()?.join("shortcut_exe.txt"))
}

pub fn install_desktop_entry(rgba: &[u8], size: u32) -> anyhow::Result<()> {
    let icon_path = sync_desktop_icon(rgba, size)?;
    let exe_path = std::env::current_exe().context("Could not determine launcher executable")?;
    for lnk in shortcut_paths() {
        create_windows_lnk(&lnk, &exe_path, &icon_path)?;
    }
    if let Ok(stamp) = shortcut_exe_stamp_path() {
        let _ = std::fs::write(stamp, exe_path.to_string_lossy().as_bytes());
    }
    Ok(())
}

pub fn remove_desktop_entry() -> anyhow::Result<()> {
    for lnk in shortcut_paths() {
        if lnk.is_file() {
            let _ = std::fs::remove_file(&lnk);
        }
    }
    if let Ok(icon) = desktop_icon_path()
        && icon.is_file()
    {
        let _ = std::fs::remove_file(&icon);
    }
    if let Ok(stamp) = shortcut_exe_stamp_path()
        && stamp.is_file()
    {
        let _ = std::fs::remove_file(&stamp);
    }
    Ok(())
}

pub fn refresh_desktop_entry_if_moved<F>(render_icon: F, size: u32) -> anyhow::Result<bool>
where
    F: FnOnce() -> Vec<u8>,
{
    if !is_desktop_entry_installed() {
        return Ok(false);
    }
    let exe_path = std::env::current_exe().context("Could not determine launcher executable")?;
    let exe_str = exe_path.to_string_lossy();
    let icon_ok = desktop_icon_path().is_ok_and(|p| p.is_file());
    if icon_ok
        && let Ok(stamp) = shortcut_exe_stamp_path()
        && let Ok(saved) = std::fs::read_to_string(&stamp)
        && saved.trim() == exe_str.as_ref()
    {
        return Ok(false);
    }
    let rgba = render_icon();
    install_desktop_entry(&rgba, size)?;
    Ok(true)
}

pub async fn run_windows_cli(
    work_dir: &Path,
    exe_path: &Path,
    args: &[String],
) -> Result<(i32, String)> {
    let output = tokio::process::Command::new(exe_path)
        .args(args)
        .current_dir(work_dir)
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await
        .with_context(|| format!("Failed running {}", exe_path.display()))?;

    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok((code, stdout))
}
