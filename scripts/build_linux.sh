#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
ARCH="$(uname -m)"
case "$ARCH" in
    x86_64)  DIST_SUBDIR="linux_x64" ;;
    aarch64) DIST_SUBDIR="linux_arm64" ;;
    *)       DIST_SUBDIR="linux_${ARCH}" ;;
esac
OUT_DIR="$ROOT_DIR/dist/$DIST_SUBDIR"
APPDIR="$ROOT_DIR/target/AppDir"
TOOLS_DIR="$ROOT_DIR/target/tools"
APPIMAGETOOL="$TOOLS_DIR/appimagetool-${ARCH}.AppImage"
OUT_FILE="$OUT_DIR/octolauncher-${VERSION}-${ARCH}.AppImage"

echo "Building octolauncher v${VERSION} (${ARCH})..."
cargo build --release --locked

rm -rf "$APPDIR"
mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
    "$APPDIR/usr/share/metainfo" \
    "$OUT_DIR" \
    "$TOOLS_DIR"

cp "$ROOT_DIR/target/release/octolauncher" "$APPDIR/usr/bin/octolauncher"
chmod 0755 "$APPDIR/usr/bin/octolauncher"
cp "$ROOT_DIR/assets/icons/octolauncher.png" "$APPDIR/octolauncher.png"
cp "$ROOT_DIR/assets/icons/octolauncher.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/octolauncher.png"

cat > "$APPDIR/usr/share/metainfo/io.github.jonasalv.octolauncher.appdata.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>io.github.jonasalv.octolauncher</id>
  <name>OctoWoW Launcher</name>
  <summary>Native launcher for OctoWoW (Mysteries of Azeroth)</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>MIT</project_license>
  <developer id="io.github.jonasalv">
    <name>JonasAlv</name>
  </developer>
  <description>
    <p>A fast, native, cross-platform Rust launcher for OctoWoW (Mysteries of Azeroth) with client verification, tweaks, addons, mods, HD packs, and official artworks.</p>
  </description>
  <launchable type="desktop-id">io.github.jonasalv.octolauncher.desktop</launchable>
  <content_rating type="oars-1.1"/>
  <url type="homepage">https://github.com/JonasAlv/octolauncher</url>
  <releases>
    <release version="${VERSION}" date="$(date -u +%Y-%m-%d)"/>
  </releases>
</component>
EOF

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
exec "$HERE/usr/bin/octolauncher" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

cat > "$APPDIR/io.github.jonasalv.octolauncher.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=OctoWoW Launcher
Comment=Native launcher for OctoWoW
Exec=octolauncher
Icon=octolauncher
Terminal=false
Categories=Game;
StartupWMClass=octolauncher
EOF
cp "$APPDIR/io.github.jonasalv.octolauncher.desktop" \
    "$APPDIR/usr/share/applications/io.github.jonasalv.octolauncher.desktop"

if [ ! -f "$APPIMAGETOOL" ]; then
    echo "Downloading appimagetool (${ARCH})..."
    curl -fsSL \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage" \
        -o "$APPIMAGETOOL"
    chmod +x "$APPIMAGETOOL"
fi

echo "Packaging $OUT_FILE..."
APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" "$APPIMAGETOOL" "$APPDIR" "$OUT_FILE"
chmod +x "$OUT_FILE"

(cd "$OUT_DIR" && sha256sum "$(basename "$OUT_FILE")" > "$(basename "$OUT_FILE").sha256")
echo "Built: $OUT_FILE"
