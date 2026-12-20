use egui::{Color32, IconData};
use resvg::{tiny_skia, usvg};

use crate::ui::theme::Palette;

const OCTO_SILHOUETTE_SVG: &str = include_str!("../../assets/icons/octopus_silhouette.svg");

fn color_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Rasterizes the fixed launcher icon SVG into a straight-RGBA buffer at `size`x`size`.
pub fn render_octopus_rgba(color: Color32, size: u32) -> Vec<u8> {
    let svg_markup = OCTO_SILHOUETTE_SVG.replace("#8a40d9", &color_hex(color));
    let Ok(tree) = usvg::Tree::from_data(svg_markup.as_bytes(), &usvg::Options::default()) else {
        return vec![0u8; (size * size * 4) as usize];
    };
    let Some(mut pixmap) = tiny_skia::Pixmap::new(size, size) else {
        return vec![0u8; (size * size * 4) as usize];
    };

    let tree_size = tree.size();
    let pad = (size as f32) * 0.06;
    let avail = (size as f32 - pad * 2.0).max(1.0);
    let scale = (avail / tree_size.width()).min(avail / tree_size.height());
    let tx = (size as f32 - tree_size.width() * scale) * 0.5;
    let ty = (size as f32 - tree_size.height() * scale) * 0.5;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let mut rgba = pixmap.take();
    // tiny_skia outputs premultiplied RGBA; convert to straight RGBA for window/tray icons.
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = a as f32 / 255.0;
            px[0] = ((px[0] as f32 / af).round()).min(255.0) as u8;
            px[1] = ((px[1] as f32 / af).round()).min(255.0) as u8;
            px[2] = ((px[2] as f32 / af).round()).min(255.0) as u8;
        }
    }
    rgba
}

pub fn crest_window_icon(palette: Palette, size: u32) -> IconData {
    IconData {
        rgba: render_octopus_rgba(palette.accent, size),
        width: size,
        height: size,
    }
}

pub fn render_tray_rgba(palette: Palette, size: u32) -> Vec<u8> {
    render_octopus_rgba(palette.accent, size)
}

pub fn render_shortcut_rgba(palette: Palette, size: u32) -> Vec<u8> {
    render_octopus_rgba(palette.accent, size)
}
