# OctoWoW Launcher (`octo-rs`) UI/UX & Replicability Guidelines

This document is the canonical UI/UX specification for **OctoWoW Launcher (`octo-rs`)**. All UI work uses **`egui` / `eframe 0.38` (`glow`)** following **idiomatic Rust** and **`egui` immediate-mode design guidelines**, and supports two embedded themes: **Warcraft** *(default)* and **Modern Solid** *(stock COSMIC Dark/Light)*.

---

## 1. Core Rules (Non-Negotiable)

1. **Replicability ("One Way to Do Things")**
   - Never hardcode user- or machine-specific paths (`/home/...`, `/tmp/...`).
   - All builds and checks must use `--locked` against `Cargo.lock`.
   - `src/core/` and `src/platform/` must remain **100% UI-free** (zero `egui`/`eframe` imports).
   - All styling, colors, radii, fonts, and frame styles live exclusively in [theme.rs](file:///home/me/vscode/octo-rs/src/ui/theme.rs), resolved from dev-only embedded specs in `assets/themes/*.toml` via [config/theme.rs](file:///home/me/vscode/octo-rs/src/config/theme.rs). Views in `src/ui/tabs/`, `src/ui/modals/`, and `src/ui/app.rs` must never construct inline theme colors.
2. **Idiomatic `egui` Immediate-Mode Loop & Async Tasks**
   - **Direct state mutation for synchronous UI:** Inside `eframe::App::ui()` and tab/modal views, mutate local/UI state directly on `&mut OctoApp` (tabs, search filters, pagination, toggles, form fields, modal open/close) and call `persist()` when preferences change. Do **not** wrap simple synchronous UI state changes in Elm-style `Message` round-trips.
   - **Channels strictly for async/external events:** Use `mpsc` + `UiTask` on the shared `tokio` runtime only for non-blocking background work (HTTP, downloads, hashing, archive extraction, process spawning, tray/theme events), drained in `eframe::App::logic()` with zero UI pass when hidden in the tray.
   - **Zero blocking I/O in `ui()`:** Never perform network requests, heavy disk I/O, or blocking waits on the UI thread.
3. **Dual-Theme Architecture (`Warcraft` & `Modern Solid`)**
   - **Warcraft *(default)*:** Painted background (`default_bg.jpg` or selected artwork) with 10% background-derived surface tinting, warm obsidian surfaces, bronze-gold frames, Warcraft Gold (`#E29F17`) accent, `Goodmountain` display font, `JetBrains Mono` technical/numeric font, and open gold-underlined navigation/branch tabs.
   - **Modern Solid:** Follows System76 COSMIC Desktop UX Guidelines — solid neutral Dark/Light surfaces (default Dark, or System/Light), 0% surface tinting, system accent color, default system sans font everywhere, `1px` neutral borders, and rounded segmented pill bars.

---

## 2. egui Architecture & Module Layout

- `src/ui/app.rs` — Top-level `OctoApp` state, `eframe::App` impl (`logic()` + `ui()`), and async event dispatch. Keep window chrome (frameless header, footer, resize handles) separated into focused helpers/modules.
- `src/ui/task.rs` — `UiTask<M>` and `stream_channel` running async futures/streams on the shared `tokio` runtime and waking `egui::Context` on completion.
- `src/ui/update/` — Background task launchers and async event handlers (`window.rs`, `launcher.rs`, `settings.rs`, `addons_mods.rs`).
- `src/ui/tabs/` — Primary tab views (`news`, `addons`, `mods`/`hd_packs`/`tweaks`, `artworks`, `theme`), each taking `&mut OctoApp` directly for synchronous UI state.
- `src/ui/modals/` — Overlay dialogs (`settings`, `hd_packs`, `addon_detail`) rendered over a dimmed backdrop.
- `src/ui/widgets.rs` — Shared reusable primitives (`nav_tab_button`, `branch_tab_button`, `sub_tabs_bar`, `toggle_row`, `input_row`, `primary_cta_button`, `outlined_button`, `icon_button`, `subtle_rule`, `draw_cover_image`).
- `src/ui/tokens.rs` — Single source of truth for typography, icon, spacing, and control dimension constants.
- `src/ui/theme.rs` — `Palette`, `Radii`, `install_fonts()`, `icons::*`, and `panel_frame()` / `segmented_bar_frame()` builders resolved from `ThemeSpec`.
- `src/ui/logo.rs` — Monochrome SVG logos rasterized via `resvg` into `egui::IconData` / straight RGBA for window, tray, and desktop shortcut icons.
- `src/ui/tray.rs` — System tray integration (`Show` / `Hide` + `Quit`) with theme-aware icon.

### Performance & Rendering Rules
- Renderer is OpenGL **`eframe::Renderer::Glow`** (zero `wgpu`/`naga` overhead).
- While hidden in the tray, `eframe::App::logic()` runs timers without executing `ui()`.
- Paginate large lists/galleries, pre-resize cached thumbnails once on disk, and retain only visible page textures in `artwork_thumbs`.

---

## 3. Visual Hierarchy & Tokens

Defined in [theme.rs](file:///home/me/vscode/octo-rs/src/ui/theme.rs) via `Palette`:

### Surface Hierarchy
| Token | Role |
|---|---|
| `canvas` | Main window background |
| `panel` | Header, tab strip, modal body, and grouped list container |
| `card` | Individual cards (news posts, addon rows, setting groups) |
| `elevated` | Hover states, dropdown menus, secondary buttons |
| `divider` | `1px` subtle borders separating cards/rows |
| `window_border` | `1px` outer border for frameless window & modal contrast (essential on light themes against light desktop backgrounds) |
| `text_primary` | Headings, active labels, primary values |
| `text_secondary` | Descriptions, subtitles, metadata |
| `text_muted` | Disabled/placeholder hints |
| `accent` | Active tab pill, primary CTA (`Play` / `Install`), active toggles |
| `accent_fg` | WCAG AA contrast-adjusted accent color for standalone links and highlighted text |
| `accent_text` | Contrast-computed foreground text on `accent` fills |
| `danger` | Destructive actions, errors, missing-dependency alerts |

### Corner Roundness (`CornerRoundness`)
All surfaces, cards, controls, and pills derive their radius from `Radii::from_roundness(roundness)`:
- `Square`: `0.0` across all tokens
- `SlightlySquare` (default): `surface: 6.0`, `card: 5.0`, `control: 4.0`, `pill: 4.0`
- `SlightlyRound`: `surface: 12.0`, `card: 10.0`, `control: 8.0`, `pill: 8.0`
- `Round`: `surface: 16.0`, `card: 14.0`, `control: 10.0`, `pill: 999.0`

### Themes & Backgrounds (`LauncherTheme`)
- Built-in theme specs are dev-only embedded TOMLs (`assets/themes/warcraft.toml`, `assets/themes/modern_solid.toml`) validated by unit tests.
- **`Warcraft` *(default)*:** Painted background (`default_bg.jpg` or selected artwork) with 10% background-derived surface tinting, warm obsidian translucent frames, Warcraft Gold (`#E29F17`) accent, `Goodmountain` display font, and `JetBrains Mono` for numbers/dates/versions.
- **`Modern Solid`:** Solid neutral Dark/Light surfaces (default `Dark`, plus `System` and `Light` selector), 0% tinting, system accent color, system sans font everywhere, and rounded segmented pill bars.

---

## 4. Component & Layout Guidelines

### Single-Card Flat Layout
- Each tab uses **one main `panel_frame()`** (or two side-by-side column frames on `News`) with `1px` `subtle_rule` dividers between rows — no nested list boxes inside the main panel. *(Artwork preview tiles keep individual image cards.)*

### Frameless Window & Header
- Custom frameless window (`with_decorations(false)`) with edge resize handles and header drag region.
- **Left:** Fixed-width centered header crest slot switching between `1.12` (`header_logo.png`) and `Forever` (`header_logo_forever.png`).
- **Center:** Open `Goodmountain` tabs with gold underline (`Warcraft`) or rounded segmented pill bar (`Modern Solid`).
- **Right:** Locale dropdown, Settings gear, and window controls (`Minimize`, `Maximize`/`Restore`, `Close`).

### Recommended & Installed Indicators
- **Installed / enabled items** (addons, mods, HD packs, enabled toggles) use **accent-colored name highlighting (`accent_label`)**.
- **Recommended items / defaults** are marked with a **Tabler `STAR` icon (`icons::STAR`)** — never prefix glyphs or emojis.

### Bottom Action Bar
- **Left:** Priority login link + live status / progress bar.
- **Right:** `1.12 | Forever` branch switcher, `Verify` / `Cancel`, and primary `Install` / `Play` CTA button.

---

## 5. Icons & Typography

- **Icon Pack (Mandatory):** Use **exclusively** MIT-licensed **Tabler Icons** (`assets/tabler-icons.ttf`, exposed via `TABLER_FONT`, `icons::*`, and `tabler_icon()` in [theme.rs](file:///home/me/vscode/octo-rs/src/ui/theme.rs)).
- **Forbidden:** Never mix icon fonts (`codicon.ttf`, Material Icons, etc.) and never use raw Unicode symbols or emojis (`●`, `▸`, `★`, `⚙`, `✖`) as UI icons.
- **Sizing:** Use consistent integer sizes (`12`, `14`, `16`, `18`) matching surrounding typography and button dimensions.
- **Typography:** Use the system default sans-serif font for body/UI; use modular MIT title fonts (`assets/fonts/`, default `Azerothian`) for the header brand title; use monospace only for hex/logs/paths where alignment matters.
