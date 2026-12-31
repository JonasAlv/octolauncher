pub mod instance;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtonInstall {
    pub name: String,
    pub path: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
pub use linux::{
    WINE_CACHYOS_BIN, has_system_wine, has_umu_run, has_wine_cachyos, install_desktop_entry,
    is_desktop_entry_installed, is_game_running, launch_game, launch_game_with_args,
    list_proton_versions, refresh_desktop_entry_if_moved, remove_desktop_entry, run_windows_cli,
};

#[cfg(target_os = "windows")]
pub use windows::{
    install_desktop_entry, is_desktop_entry_installed, is_game_running, launch_game,
    launch_game_with_args, refresh_desktop_entry_if_moved, remove_desktop_entry, run_windows_cli,
};

pub(crate) fn encode_png_rgba(rgba: &[u8], size: u32) -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder.write_image(rgba, size, size, image::ExtendedColorType::Rgba8)?;
    Ok(out)
}
