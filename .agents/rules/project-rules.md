# OctoWoW Launcher (`octo-rs`) Agent & Contributor Rules

All contributors and AI agents working in this repository must follow these rules.

---

## 1. Three Primary Engineering Rules

1. **Replicability ("One Way to Do Things")**
   - Keep builds 100% reproducible on any standard Linux or Windows environment: zero hardcoded user/machine paths, `--locked` Cargo commands against `Cargo.lock`, and `Cargo.toml` as the single source of version and dependency truth.
   - **Clean frontend/backend separation & modularity:**
     - **Backend (`src/core/`, `src/platform/`, `src/config/`):** 100% UI-free (zero `egui`/`eframe` imports or UI types). Keep each domain in its own focused module under `src/core/`, OS-specific code under `src/platform/`, and schema/path/theme-spec helpers under `src/config/`.
     - **Frontend (`src/ui/`):** Strictly presentation, app state (`app.rs`), async task wrapper (`task.rs`), message handlers (`update/`), views (`tabs/`, `modals/`), and shared styling/primitives (`theme.rs`, `tokens.rs`, `widgets.rs`, `logo.rs`, `tray.rs`). Never put networking, hashing, file-system mutations, or process spawning in `src/ui/`, and never let `app.rs` absorb tab/modal view logic.
     - **Modern Rust module layout:** When splitting a module into submodules, prefer `foo.rs` + `foo/bar.rs` over nested `mod.rs` files to avoid duplicate `mod.rs` names in the file tree.
   - **Data-driven modularity:** Model extensible catalogs (mods, HD packs, addons, logos, title fonts, theme presets, tweaks) as declarative registries/enums backed by shared install, cache, and rendering pipelines so adding a new entry requires a single data definition rather than duplicated logic or UI boilerplate.
   - **No duplicated logic:** Reuse shared helpers (`resolve_path_ci`, `theme::*_style`, `widgets::*`) instead of copy-pasting path lookups, HTTP clients, or widget styles across modules.

2. **Idiomatic Rust & `egui` (`eframe` + `glow`) Architecture**
   - Write idiomatic, convention-safe Rust following standard community practices and `egui` immediate-mode design guidelines (no Elm-architecture boilerplate).
   - Follow [UIUX.md](UIUX.md) for all UI work: mutate synchronous UI state directly inside `ui()` and call `persist()` when preferences change; use `mpsc` channels and `UiTask` on the shared `tokio` runtime strictly for background async work and external events drained in `eframe::App::logic()`.
   - Keep centralized `Palette`/`Radii` tokens in `src/ui/theme.rs` backed by dev-only embedded `assets/themes/*.toml` specs, a single main `panel_frame()` per tab (no nested list boxes), and exclusive use of **Tabler Icons** (`assets/fonts/tabler-icons.ttf`).
   - Support both `LauncherTheme::Warcraft` (default custom Warcraft skin) and `LauncherTheme::ModernSolid` (stock COSMIC Dark/Light guidelines).

3. **No Fallbacks / Fail Fast**
   - Never add or keep legacy compatibility shims, JSON config fallbacks (TOML `config.toml` is the only config format), or silent error-swallowing branches for superseded prototypes.
   - When replacing an implementation, delete the old path completely and surface clear, contextual errors (`anyhow::Context` / `thiserror`).
   - Only keep explicit branching when required by actively supported runtime targets (e.g., `#[cfg(target_os = "linux")]` vs `windows`, `umu-run` vs Steam Proton vs `System Wine` / `wine-cachyOS`, or `wgpu` vs `tiny-skia` software rendering).

---

## 2. Batched Change & Verification Workflow

For multi-layer changes, work **bottom-up by dependency order**:

1. **Batch 1 — `src/config/`** *(Schema, defaults, TOML serialization, path helpers)*
2. **Batch 2 — `src/platform/`** *(OS process spawning, Proton/UMU/Wine detection, prefix layout)*
3. **Batch 3 — `src/core/`** *(Domain logic: client verification, patching, launching, addons, mods, packs, media/news)*
4. **Batch 4 — `src/ui/`** *(Theme tokens, widgets, modals, tabs, update handlers, `app.rs` wiring)*

Verify each batch compiles cleanly before moving to the next.

---

## 3. Runtime, Security & Performance Invariants

- **Non-blocking UI thread:** Never run synchronous network requests, archive extraction, full-file SHA-1 hashing, or blocking process waits on the `egui` UI thread. Always run them in `tokio` tasks via `UiTask::perform` / `stream_channel` (or `tokio::task::spawn_blocking` for CPU/disk-heavy loops).
- **No `.unwrap()` or `.expect()` in runtime code:** Always propagate errors (`?`), use pattern matching (`let ... else`), or provide explicit defaults (`unwrap_or*`) — enforced by Clippy `unwrap_used = "deny"` and `expect_used = "deny"`.
- **Unsafe code policy:** Avoid `unsafe` wherever safe Rust exists. Any unavoidable `unsafe` block **must** have an explicit `// SAFETY: ...` comment explaining why the invariants hold (enforced at compile time by Clippy's `undocumented_unsafe_blocks = "deny"`).
- **Logging & Privacy:** Store structured `tracing` logs locally under `~/.config/octolauncher/logs/` with timestamped filenames and hardware/OS diagnostics, rotating to keep the 10 most recent log files. Never auto-upload logs or transmit user credentials/tokens without explicit user action.
- **Caching & Non-Destructive Storage:** Persist all local metadata caches as **TOML** inside the config directory using atomic writes (`.tmp` → rename). For large multi-GB `.mpq` packs, toggling off must park files (`.mpq.disabled`) rather than deleting them; only explicit delete actions remove files from disk.
- **Cross-platform path safety:** Always use `resolve_path_ci` when accessing files inside the WoW client directory so Linux case-sensitive filesystems behave identically to Windows. Validate manifest paths and archive entries against path traversal (`..`, root, or prefix components) before reading, writing, or deleting.
- **Network & Manifest Integrity:** Verify client files with SHA-1 (`sha1`) against `manifest.json`, verify mod/pack files with SHA-256 (`sha2`) where defined, and use the `node-fetch/1.0 (+https://github.com/bitinn/node-fetch)` User-Agent on `octowow.st` endpoints protected by BlazingFastWeb.
- **Memory & Pagination:** Paginate large lists/galleries, resize cached thumbnails once on disk, and clear tab-scoped image handles when navigating away from heavy media tabs so RAM stays flat.
- **Prefix isolation:** Keep Wine/Proton prefixes separated inside `~/.config/octolauncher/prefix/` (`umu/`, `proton/`, `wine/`).

---

## 4. Required Verification Before Finishing Changes

Run the full Rust verification harness before considering any task complete:

```bash
./scripts/check.sh
```

Which runs:
```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
plus enforces zero `egui`/`eframe`/`iced` references in `src/core/` and `src/platform/`.

All checks must pass with **0 formatting diffs, 0 warnings, and 0 errors** (`warnings = "deny"` / `-D warnings` and `undocumented_unsafe_blocks = "deny"` are enforced).
- **Handle warnings cleanly:** Fix the underlying cause (remove dead code, fix types/borrows, or satisfy the invariant) — never silence warnings with `#[allow(...)]`, `#[expect(...)]`, or dummy workarounds.

---

## 5. Linter Authority & Severity Floor

- **Linter Authority (Zero Nitpicks):** `cargo fmt` and `cargo clippy` (`-D warnings` + `[lints.clippy]` in `Cargo.toml`) are the sole authority for formatting, style, naming, and micro-hygiene. Never report or apply subjective style preferences or "nice-to-haves" that `rustfmt` and `clippy` already pass.
- **Severity Floor:** Only report or apply findings that meet at least one concrete bar:
  1. **Bugs, races, panics, or resource leaks** (unhandled `Result`/channel drops, deadlocks, UI hangs, broken state transitions, file corruption).
  2. **Security, replicability, or `.agents/rules/` violations** (hardcoded paths, missing `// SAFETY:` comments, `egui`/`eframe` leaked into `core`/`platform`, inline theme colors in views, legacy fallbacks).
  3. **Measurable performance regressions** (UI-thread blocking, redundant per-frame allocations/I/O in `ui()`, unnecessary disk/network I/O).
  4. **High-leverage structural deepening (`Strong` only)** — collapses significant duplication, breaks up a god-function/monolith, or fixes a real untestable seam (never `Speculative` abstractions or trivial 1-caller wrappers).
- **Zero-Finding Stop Rule:** If nothing clears the floor, state **"No high-severity findings"** and stop — never invent minor suggestions to fill a list.
- **Evidence Over Speculation:** Distinguish clearly between behavior verified by running tests/builds vs. code inspection alone. Never tune magic numbers or apply speculative micro-optimizations without a concrete reproducer or measurement.

---

## 6. Readability & Invariants (Cognitive Load)

- **Early returns over deep nesting:** Prefer guard clauses (`let ... else`, early `return` / `continue` / `bail!`) over nested `if/else` pyramids. Only extract helpers when they collapse real duplication or encapsulate an invariant (never 1-caller shallow wrappers).
- **Comment the *why*, never the *what*:** Document non-obvious invariants, binary patch offsets, WAF workarounds, and `// SAFETY:` preconditions — never restate self-evident Rust code.
- **Scoped to touched code:** Apply readability cleanup only to code you are already modifying unless a monolith clears Section 5's `Strong` bar.

---

## 7. Commit Message Convention

- Match the repository's Conventional-Commit-style subject format: `<type>(<scope>[, <scope>...]): <short description>`.
- Use a lowercase type and concise lowercase scope names that identify the affected area (`ui`, `updater`, `patcher`, `platform`, `config`, `addons`, `mods`, `news`, `rules`, `build`). For changes spanning multiple areas, list scopes separated by commas.
- Keep the subject brief and specific (`fix`, `feat`, `perf`, `refactor`, `docs`, `chore`). Never use an unscoped, title-case subject.
- Add an optional commit body after a blank line when useful to explain additional context without repeating the subject.

Examples:

```text
fix(updater): parse manifest root wrapper and verify files with sha1

The octowow.st manifest endpoint wraps the directory tree under a root
key and uses 40-character SHA-1 hashes rather than SHA-256.
```
