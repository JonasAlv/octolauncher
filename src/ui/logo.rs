use egui::IconData;

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icons/octolauncher.png");

/// Decodes the embedded launcher icon PNG into straight RGBA pixels.
pub fn app_icon_rgba() -> (Vec<u8>, u32, u32) {
    match image::load_from_memory(APP_ICON_PNG) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            (rgba.into_raw(), w, h)
        }
        Err(_) => (vec![0u8; 4], 1, 1),
    }
}

pub fn window_icon() -> IconData {
    let (rgba, width, height) = app_icon_rgba();
    IconData {
        rgba,
        width,
        height,
    }
}
