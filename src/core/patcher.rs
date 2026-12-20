use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::config::{ClientLocale, Preferences, ServerKind, resolve_path_ci};

const LOCALE_NAMES: [&str; 8] = [
    "enUS", "koKR", "frFR", "deDE", "zhCN", "zhTW", "esES", "xxYY",
];

fn locale_name_offset(index: usize) -> usize {
    0x45591c - index * 8
}

fn carrier_name(index: usize) -> &'static str {
    LOCALE_NAMES[index]
}

fn write_bytes(buf: &mut [u8], offset: usize, bytes: &[u8]) -> Result<()> {
    let end = offset
        .checked_add(bytes.len())
        .context("Offset overflow while patching WoW.exe")?;
    if end > buf.len() {
        bail!(
            "Patch offset {:#x}..{:#x} out of bounds for WoW.exe ({} bytes)",
            offset,
            end,
            buf.len()
        );
    }
    buf[offset..end].copy_from_slice(bytes);
    Ok(())
}

fn write_f32_le(buf: &mut [u8], offset: usize, val: f32) -> Result<()> {
    write_bytes(buf, offset, &val.to_le_bytes())
}

fn write_u16_le(buf: &mut [u8], offset: usize, val: u16) -> Result<()> {
    write_bytes(buf, offset, &val.to_le_bytes())
}

fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16> {
    let slice = buf
        .get(offset..offset + 2)
        .context("Offset out of bounds reading u16")?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

pub fn patch_executable(client_dir: &Path, prefs: &Preferences) -> Result<()> {
    let exe_path = resolve_path_ci(client_dir, &["WoW.exe"]);
    if !exe_path.is_file() {
        bail!("WoW.exe not found at {}", exe_path.display());
    }

    let mut buf = std::fs::read(&exe_path)
        .with_context(|| format!("Failed to read {}", exe_path.display()))?;

    const MIN_WOW_EXE_SIZE: usize = 0x467958 + 4;
    if buf.len() < MIN_WOW_EXE_SIZE {
        bail!(
            "WoW.exe is incomplete or damaged ({} bytes) — click Verify to repair the client",
            buf.len()
        );
    }

    // Revert any previous locale patch before applying the selected locale
    const TAG_OFFSET: usize = 0x1b2115;
    const INDEX_OFFSET: usize = 0x253c;
    const PRISTINE_TAG: [u8; 5] = [0xa1, 0xa4, 0xa2, 0xc2, 0x00];
    const PRISTINE_INDEX: [u8; 7] = [0x33, 0xf6, 0x8b, 0xff, 0x8b, 0x04, 0xb5];

    if buf.get(TAG_OFFSET) == Some(&0xb8)
        && buf.get(INDEX_OFFSET) == Some(&0xbe)
        && buf.get(INDEX_OFFSET + 5) == Some(&0xeb)
    {
        let prev_index = buf[INDEX_OFFSET + 1] as usize;
        if let Some(&prev_carrier) = LOCALE_NAMES.get(prev_index) {
            let mut prev_tag = [0u8; 5];
            prev_tag[0] = 0xb8;
            for (i, b) in prev_carrier.as_bytes().iter().rev().enumerate() {
                prev_tag[i + 1] = *b;
            }
            if buf.get(TAG_OFFSET..TAG_OFFSET + 5) == Some(&prev_tag) {
                write_bytes(&mut buf, TAG_OFFSET, &PRISTINE_TAG)?;
                write_bytes(&mut buf, INDEX_OFFSET, &PRISTINE_INDEX)?;
                write_bytes(
                    &mut buf,
                    locale_name_offset(prev_index),
                    prev_carrier.as_bytes(),
                )?;
            }
        }
    }

    let cfg = &prefs.config;

    if cfg.large_address {
        let cur = read_u16_le(&buf, 0x126)?;
        write_u16_le(&mut buf, 0x126, cur | 0x20)?;
    }

    write_f32_le(&mut buf, 0x40fed8, cfg.far_clip)?;
    write_f32_le(&mut buf, 0x4089b4, cfg.field_of_view * (PI / 180.0))?;
    write_f32_le(&mut buf, 0x467958, cfg.frill_distance)?;
    write_bytes(
        &mut buf,
        0x3a4869,
        &[if cfg.sound_in_background { 0x27 } else { 0x14 }],
    )?;

    let auto_loot_byte = if cfg.always_auto_loot { 0x75 } else { 0x74 };
    write_bytes(&mut buf, 0x0c1ecf, &[auto_loot_byte])?;
    write_bytes(&mut buf, 0x0c2b25, &[auto_loot_byte])?;

    write_f32_le(&mut buf, 0x40c448, cfg.nameplate_range)?;
    write_f32_le(&mut buf, 0x4089a4, cfg.camera_distance)?;

    const ALLOWLIST_BYTES: [u8; 16] = [
        0x6f, 0x63, 0x74, 0x6f, 0x77, 0x6f, 0x77, 0x2e, 0x73, 0x74, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ];
    write_bytes(&mut buf, 0x45ccd8, &ALLOWLIST_BYTES)?;

    let loc_idx = prefs.locale.index();
    let carrier = carrier_name(loc_idx);
    let mut loc_tag = [0u8; 5];
    loc_tag[0] = 0xb8;
    for (i, b) in carrier.as_bytes().iter().rev().enumerate() {
        loc_tag[i + 1] = *b;
    }
    write_bytes(&mut buf, TAG_OFFSET, &loc_tag)?;
    write_bytes(
        &mut buf,
        INDEX_OFFSET,
        &[0xbe, loc_idx as u8, 0x00, 0x00, 0x00, 0xeb, 0x1f],
    )?;
    write_bytes(
        &mut buf,
        locale_name_offset(loc_idx),
        prefs.locale.tag().as_bytes(),
    )?;

    let tmp_path = client_dir.join("WoW.exe.tmp");
    std::fs::write(&tmp_path, &buf)?;
    std::fs::rename(&tmp_path, &exe_path)?;
    tracing::info!("Patched WoW.exe successfully");
    Ok(())
}

pub fn apply_config_wtf(
    client_dir: &Path,
    server: ServerKind,
    locale: ClientLocale,
    prefs: &Preferences,
) -> Result<()> {
    let wtf_dir = resolve_path_ci(client_dir, &["WTF"]);
    std::fs::create_dir_all(&wtf_dir)?;
    let config_path = resolve_path_ci(&wtf_dir, &["Config.wtf"]);

    let mut map: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(existing) = std::fs::read_to_string(&config_path) {
        for line in existing.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed
                .strip_prefix("SET ")
                .or_else(|| trimmed.strip_prefix("set "))
                && let Some((k, v)) = rest.split_once(' ')
            {
                let key = k.trim();
                if key.eq_ignore_ascii_case("realmlist") {
                    continue;
                }
                let val = v.trim().trim_matches('"').to_string();
                map.insert(key.to_string(), val);
            }
        }
    }

    if map.is_empty() {
        map.insert("scriptMemory".into(), "512000".into());
        map.insert("gxWindow".into(), "1".into());
        map.insert("gxMaximize".into(), "1".into());
        map.insert("gxCursor".into(), "1".into());
        map.insert("checkAddonVersion".into(), "0".into());
    }

    map.insert("locale".into(), carrier_name(locale.index()).to_string());
    map.insert("patchList".into(), server.patch_list().to_string());
    map.insert("realmName".into(), server.realm_name().to_string());
    map.insert("hwDetect".into(), "0".into());
    map.insert(
        "BackgroundSound".into(),
        if prefs.config.sound_in_background {
            "1"
        } else {
            "0"
        }
        .to_string(),
    );
    map.insert("farClip".into(), prefs.config.far_clip.to_string());
    map.insert(
        "CameraDistanceMax".into(),
        prefs.config.camera_distance.to_string(),
    );

    let body: String = map
        .into_iter()
        .map(|(k, v)| format!("SET {k} \"{v}\""))
        .collect::<Vec<_>>()
        .join("\n");

    let tmp_path = wtf_dir.join("Config.wtf.tmp");
    std::fs::write(&tmp_path, format!("{body}\n"))?;
    std::fs::rename(&tmp_path, &config_path)?;
    Ok(())
}

pub fn apply_realmlist(
    client_dir: &Path,
    server: ServerKind,
    priority_host: Option<&str>,
) -> Result<()> {
    let realmlist_path = resolve_path_ci(client_dir, &["realmlist.wtf"]);
    let host = priority_host.unwrap_or_else(|| server.realm_list());
    let content = format!(
        "set realmlist {}\nset patchlist {}\n",
        host,
        server.patch_list()
    );
    std::fs::write(realmlist_path, content)?;
    Ok(())
}

pub fn ensure_dxvk_conf(client_dir: &Path) -> Result<()> {
    if !resolve_path_ci(client_dir, &["d3d9.dll"]).is_file() {
        return Ok(());
    }
    let conf_path = resolve_path_ci(client_dir, &["dxvk.conf"]);
    if conf_path.is_file() {
        return Ok(());
    }
    let content = [
        "# Cap the texture memory the 32-bit client believes it has so it cannot",
        "# over-commit its address space (the common DXVK out-of-memory crash).",
        "d3d9.maxAvailableMemory = 2048",
        "d3d9.maxFrameLatency = 2",
        "dxvk.numCompilerThreads = 2",
        "dxvk.logLevel = none",
        "",
    ]
    .join("\n");
    std::fs::write(client_dir.join("dxvk.conf"), content)?;
    tracing::info!("Wrote dxvk.conf");
    Ok(())
}

pub fn clean_wdb(client_dir: &Path) -> Result<()> {
    let wdb_dir = resolve_path_ci(client_dir, &["WDB"]);
    if wdb_dir.is_dir() {
        std::fs::remove_dir_all(&wdb_dir)?;
        tracing::info!("Cleaned WDB cache directory");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_executable_rejects_truncated_exe() -> Result<()> {
        let base = std::env::temp_dir().join(format!("octo_rs_patch_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base)?;
        std::fs::write(base.join("WoW.exe"), vec![0u8; 64])?;

        let err = match patch_executable(&base, &Preferences::default()) {
            Ok(()) => anyhow::bail!("expected error for truncated WoW.exe"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("incomplete or damaged"));

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }

    #[test]
    fn apply_config_wtf_and_realmlist_write_expected_files() -> Result<()> {
        let base = std::env::temp_dir().join(format!("octo_rs_wtf_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base)?;

        let prefs = Preferences::default();
        apply_config_wtf(&base, ServerKind::Live, ClientLocale::EnUS, &prefs)?;
        apply_realmlist(&base, ServerKind::Live, None)?;

        let wtf = std::fs::read_to_string(base.join("WTF/Config.wtf"))?;
        assert!(wtf.contains("SET locale \"enUS\""));
        assert!(wtf.contains("SET farClip"));

        let realmlist = std::fs::read_to_string(base.join("realmlist.wtf"))?;
        assert!(realmlist.contains("set realmlist"));

        std::fs::write(base.join("d3d9.dll"), b"pe")?;
        ensure_dxvk_conf(&base)?;
        let dxvk_conf = std::fs::read_to_string(base.join("dxvk.conf"))?;
        assert!(dxvk_conf.contains("d3d9.maxAvailableMemory = 2048"));

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }
}
