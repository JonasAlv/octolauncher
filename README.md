### OctoWoW Launcher

A fast, native, cross-platform Rust launcher for **OctoWoW (Mysteries of Azeroth)** targeting **Linux** (Wayland/X11 + UMU/Proton/Wine) and **Windows**.

#### Downloads

[![Latest Release](https://img.shields.io/github/v/release/JonasAlv/octolauncher?style=for-the-badge&label=Release&color=8a40d9)](https://github.com/JonasAlv/octolauncher/releases/latest)
[![Total Downloads](https://img.shields.io/github/downloads/JonasAlv/octolauncher/total?style=for-the-badge&label=Downloads&color=2ea043)](https://github.com/JonasAlv/octolauncher/releases/latest)

- [![Download for Linux](https://img.shields.io/badge/Linux-AppImage-1f6feb?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/JonasAlv/octolauncher/releases/latest) — Download `octolauncher-<version>-x86_64.AppImage`, make executable (`chmod +x`), and run.
  - Requires `fuse3` on Linux (most modern distros include it; if unavailable, run with `--appimage-extract-and-run`).
- [![Download for Windows](https://img.shields.io/badge/Windows-.exe-0078d4?style=for-the-badge&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0id2hpdGUiPjxwYXRoIGQ9Ik0wIDMuNEw5LjggMi4xdjkuNEgwVjMuNHptMTAuOS0xLjVMMjQgMHYxMS41SDEwLjlWMS45ek0wIDEyLjVoOS44djkuNEwwIDIwLjZ2LTguMXptMTAuOSAwSDI0VjI0bC0xMy4xLTEuOXYtOS42eiIvPjwvc3ZnPg%3D%3D)](https://github.com/JonasAlv/octolauncher/releases/latest) — Download `octolauncher-<version>-x86_64.exe` and run.

#### Inspiration

- Built with **Rust**, **`egui` / `eframe` (`glow`)**, and **`tokio`** using immediate-mode UI state with async background tasks.
- Designed for low memory usage, local TOML caching, modular DLL/HD mod management, and one-click self-updating.


#### Development Environment & Dependencies

- **Rust Toolchain**
  - Rust stable (`edition = "2024"`) with `rustfmt` and `clippy` (`rustup component add rustfmt clippy`).
  - Uses `--locked` builds against `Cargo.lock` for reproducible builds.
- **Linux System Libraries**
  - Build tools: `cmake`, `pkg-config`
  - Windowing / UI / Tray / TLS: `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libxcursor-dev`, `libxi-dev`, `libxrandr-dev`, `libdbus-1-dev`, `libgtk-3-dev`, `libssl-dev`
  - Optional runtime (to launch WoW on Linux): `umu-launcher`, Steam Proton, or Wine (`wine-cachyos` / system Wine).
  - Optional faster rebuilds (`~/.cargo/config.toml`): `sccache` + `clang` + `mold` (`rustc-wrapper = "sccache"`, `link-arg=-fuse-ld=mold`).
- **Windows Toolchain**
  - Rust `x86_64-pc-windows-msvc` toolchain and Visual Studio C++ Build Tools (with CMake).
  - PowerShell (built into Windows 10/11).

#### Building & Running From Source

- **Clone & Run (Dev)**
  ```bash
  git clone https://github.com/JonasAlv/octolauncher.git
  cd octolauncher
  cargo run
  ```
- **Run Checks & Tests**
  - Linux: `./scripts/check.sh`
  - Windows (PowerShell): `./scripts/check.ps1`
- **Build Release Packages**
  - Linux (`.AppImage` + `.sha256` in `dist/linux_x64/`): `./scripts/build_linux.sh`
  - Windows (`.exe` + `.sha256` in `dist/windows_x64/`): `./scripts/build_windows.ps1`
