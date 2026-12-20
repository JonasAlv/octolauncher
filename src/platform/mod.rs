#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtonInstall {
    pub name: String,
    pub path: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
pub use linux::{
    WINE_CACHYOS_BIN, detect_system_accent, detect_system_dark, has_system_wine, has_umu_run,
    has_wine_cachyos, install_desktop_entry, is_desktop_entry_installed, is_game_running,
    launch_game, list_proton_versions, refresh_desktop_entry_if_moved, remove_desktop_entry,
};

#[cfg(target_os = "windows")]
pub use windows::{
    WINE_CACHYOS_BIN, detect_system_accent, detect_system_dark, has_wine_cachyos,
    install_desktop_entry, is_desktop_entry_installed, is_game_running, launch_game,
    list_proton_versions, refresh_desktop_entry_if_moved, remove_desktop_entry,
};

pub(crate) fn encode_png_rgba(rgba: &[u8], size: u32) -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder.write_image(rgba, size, size, image::ExtendedColorType::Rgba8)?;
    Ok(out)
}
