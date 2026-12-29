#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod config;
mod core;
mod platform;
mod ui;

use std::sync::Arc;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use config::{Preferences, init_log_file_path, load_preferences, prune_old_logs};
use ui::app::OctoApp;

fn log_system_info(prefs: &Preferences) {
    tracing::info!(
        "OctoWoW Launcher v{} ({} {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    #[cfg(target_os = "linux")]
    {
        if let Ok(os_rel) = std::fs::read_to_string("/etc/os-release")
            && let Some(pretty) = os_rel.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))
        {
            tracing::info!("Distro: {}", pretty.trim_matches('"'));
        }
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            let cores = cpuinfo
                .lines()
                .filter(|l| l.starts_with("processor"))
                .count();
            let model = cpuinfo
                .lines()
                .find_map(|l| l.strip_prefix("model name"))
                .and_then(|s| s.split_once(':'))
                .map(|(_, v)| v.trim())
                .unwrap_or("Unknown CPU");
            tracing::info!("CPU: {} ({} threads)", model, cores);
        }
        if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo")
            && let Some(kb_str) = meminfo
                .lines()
                .find_map(|l| l.strip_prefix("MemTotal:"))
                .and_then(|s| s.split_whitespace().next())
            && let Ok(kb) = kb_str.parse::<u64>()
        {
            tracing::info!("RAM: {} MB", kb / 1024);
        }
        if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("card") && !name.contains('-') {
                    let uevent = entry.path().join("device/uevent");
                    if let Ok(raw) = std::fs::read_to_string(uevent) {
                        let driver = raw
                            .lines()
                            .find_map(|l| l.strip_prefix("DRIVER="))
                            .unwrap_or("unknown");
                        let pci_id = raw
                            .lines()
                            .find_map(|l| l.strip_prefix("PCI_ID="))
                            .unwrap_or("unknown");
                        tracing::info!("GPU ({name}): driver={driver}, pci_id={pci_id}");
                    }
                }
            }
        }
        let has_umu = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join("umu-run").is_file()))
            .unwrap_or(false);
        let has_cachy = platform::has_wine_cachyos();
        let proton_count = platform::list_proton_versions().len();
        tracing::info!(
            "Runners: umu-run={has_umu}, wine-cachyOS={has_cachy}, steam_protons={proton_count}"
        );
    }

    tracing::info!(
        "Config: server={:?}, locale={}, client_dir={:?}",
        prefs.server,
        prefs.locale.tag(),
        prefs.client_dir
    );
}

fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    if std::env::args().any(|a| a == "--tray") {
        let Some(instance) = platform::instance::SingleInstance::acquire(false) else {
            return Ok(());
        };
        if ui::tray::run_tray_only(&instance)
            && let Ok(exe) = std::env::current_exe()
        {
            drop(instance);
            let _ = std::process::Command::new(exe).spawn();
        }
        return Ok(());
    }

    let restarted = std::env::args().any(|a| a == "--restarted");
    let Some(instance) = platform::instance::SingleInstance::acquire(restarted) else {
        return Ok(());
    };
    let instance = Arc::new(instance);

    let file_layer = init_log_file_path().ok().and_then(|path| {
        let parent = path.parent()?;
        let filename = path.file_name()?.to_str()?;
        std::fs::create_dir_all(parent).ok()?;
        let appender = tracing_appender::rolling::never(parent, filename);
        prune_old_logs(parent, 10);
        Some(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(appender),
        )
    });

    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("warn,octolauncher=debug")),
        )
        .with(tracing_subscriber::fmt::layer())
        .with(file_layer)
        .init();

    tracing::info!("OctoLauncher (octolauncher / egui) starting...");

    let prefs = load_preferences();
    log_system_info(&prefs);

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => Arc::new(rt),
        Err(e) => {
            tracing::error!("Failed to start tokio runtime: {e}");
            return Ok(());
        }
    };

    let icon = ui::logo::window_icon();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("octolauncher")
            .with_title(format!("OctoWoW Launcher — {}", prefs.server.realm_name()))
            .with_inner_size([
                ui::theme::DEFAULT_WINDOW_WIDTH,
                ui::theme::DEFAULT_WINDOW_HEIGHT,
            ])
            .with_min_inner_size([
                ui::theme::DEFAULT_WINDOW_WIDTH,
                ui::theme::DEFAULT_WINDOW_HEIGHT,
            ])
            .with_decorations(false)
            .with_transparent(false)
            .with_icon(Arc::new(icon)),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    #[cfg(target_os = "linux")]
    let hide_to_tray = Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(target_os = "linux")]
    let hide_flag = Arc::clone(&hide_to_tray);

    let instance_for_app = Arc::clone(&instance);
    let res = eframe::run_native(
        "OctoWoW Launcher",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(OctoApp::new(
                cc,
                rt,
                prefs,
                instance_for_app,
                #[cfg(target_os = "linux")]
                hide_flag,
            )))
        }),
    );

    #[cfg(target_os = "linux")]
    if hide_to_tray.load(std::sync::atomic::Ordering::Relaxed)
        && let Ok(exe) = std::env::current_exe()
    {
        drop(instance);
        let _ = std::process::Command::new(exe).arg("--tray").spawn();
    }

    res
}
