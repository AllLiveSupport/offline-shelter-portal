#!/usr/bin/env bash
set -euo pipefail

VER="2.0.0"
APP_NAME="siginak-portal"
OUT="/out"
WORK="/work"
mkdir -p "$OUT" /build/target-linux /build/target-win /xwin-cache

echo "=== [1/6] Linux x86_64 (glibc 2.35 Ubuntu 22.04) Release Derlemesi ==="
export RUSTFLAGS="-C relro-level=full -C link-arg=-Wl,-z,relro,-z,now,-z,noexecstack"
CARGO_TARGET_DIR=/build/target-linux cargo build --release --manifest-path "$WORK/siginak-app/Cargo.toml"
CARGO_TARGET_DIR=/build/target-linux cargo build --release --manifest-path "$WORK/acil-harita-app/Cargo.toml"
unset RUSTFLAGS

BIN_PORTAL="/build/target-linux/release/siginak-app"
BIN_MAP="/build/target-linux/release/acil-harita"
strip --strip-unneeded "$BIN_PORTAL" "$BIN_MAP"

rm -f "$OUT/SIGINAK_LINUX_PORTABLE" "$OUT/ACIL_HARITA_LINUX_PORTABLE"
cp "$BIN_PORTAL" "$OUT/SIGINAK_LINUX_PORTABLE"
cp "$BIN_MAP" "$OUT/ACIL_HARITA_LINUX_PORTABLE"
chmod +x "$OUT/SIGINAK_LINUX_PORTABLE" "$OUT/ACIL_HARITA_LINUX_PORTABLE"

echo "=== [2/6] Debian/Ubuntu (.deb) Paketi ==="
DEB_ROOT="/build/deb/${APP_NAME}_${VER}_amd64"
rm -rf "$DEB_ROOT"
mkdir -p \
  "$DEB_ROOT/DEBIAN" \
  "$DEB_ROOT/usr/bin" \
  "$DEB_ROOT/usr/share/applications" \
  "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps" \
  "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps" \
  "$DEB_ROOT/usr/share/doc/${APP_NAME}"

cp "$BIN_PORTAL" "$DEB_ROOT/usr/bin/siginak-portal"
cp "$BIN_MAP" "$DEB_ROOT/usr/bin/acil-harita"
chmod 755 "$DEB_ROOT/usr/bin/siginak-portal" "$DEB_ROOT/usr/bin/acil-harita"
cp "$WORK/packaging/assets/siginak-portal.desktop" "$DEB_ROOT/usr/share/applications/siginak-portal.desktop"
cp "$WORK/packaging/assets/acil-harita.desktop" "$DEB_ROOT/usr/share/applications/acil-harita.desktop"
cp "$WORK/packaging/assets/siginak-portal.png" "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/siginak-portal.png"
cp "$WORK/packaging/assets/siginak-portal.svg" "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps/siginak-portal.svg"
cp "$WORK/packaging/assets/KURULUM_OKU.txt" "$DEB_ROOT/usr/share/doc/${APP_NAME}/README.txt"

INSTALLED_KB=$(du -sk "$DEB_ROOT/usr" | awk '{print $1}')
cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: ${APP_NAME}
Version: ${VER}
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_KB}
Maintainer: SIGINAK PORTAL <support@siginak-portal.local>
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1, ca-certificates
Description: Cevrimdisi Bilgi, Harita, Ceviri ve Yapay Zeka Portali
 Kiwix ZIM arsivi, Turkiye 81 il vektor/uydu harita, Argos cok dilli ceviri,
 PDF/RAG ve yerel LLM (Qwen) yonetim merkezi.
EOF

cat > "$DEB_ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
EOF
chmod 755 "$DEB_ROOT/DEBIAN/postinst"
desktop-file-validate "$DEB_ROOT/usr/share/applications/siginak-portal.desktop"
desktop-file-validate "$DEB_ROOT/usr/share/applications/acil-harita.desktop"
dpkg-deb --build --root-owner-group "$DEB_ROOT" "$OUT/${APP_NAME}_${VER}_amd64.deb"

echo "=== [3/6] Fedora/RHEL/openSUSE (.rpm) Paketi ==="
RPM_TOP="/build/rpmbuild"
rm -rf "$RPM_TOP"
mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
cat > "$RPM_TOP/SPECS/siginak-portal.spec" <<EOF
%global debug_package %{nil}
Name:           ${APP_NAME}
Version:        ${VER}
Release:        1
Summary:        Cevrimdisi Bilgi, Harita, Ceviri ve Yapay Zeka Portali
License:        GPL-3.0-only
URL:            https://github.com/AllLiveSupport/offline-shelter-portal

%description
Kiwix ZIM arsivi, Turkiye 81 il vektor/uydu harita, Argos cok dilli ceviri,
PDF/RAG ve yerel LLM yonetim merkezi.

%install
mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/256x256/apps
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/scalable/apps
install -m 755 "$BIN_PORTAL" %{buildroot}%{_bindir}/siginak-portal
install -m 755 "$BIN_MAP" %{buildroot}%{_bindir}/acil-harita
install -m 644 "$WORK/packaging/assets/siginak-portal.desktop" %{buildroot}%{_datadir}/applications/siginak-portal.desktop
install -m 644 "$WORK/packaging/assets/acil-harita.desktop" %{buildroot}%{_datadir}/applications/acil-harita.desktop
install -m 644 "$WORK/packaging/assets/siginak-portal.png" %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/siginak-portal.png
install -m 644 "$WORK/packaging/assets/siginak-portal.svg" %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/siginak-portal.svg

%files
%{_bindir}/siginak-portal
%{_bindir}/acil-harita
%{_datadir}/applications/siginak-portal.desktop
%{_datadir}/applications/acil-harita.desktop
%{_datadir}/icons/hicolor/256x256/apps/siginak-portal.png
%{_datadir}/icons/hicolor/scalable/apps/siginak-portal.svg
EOF
rpmbuild --define "_topdir $RPM_TOP" -bb "$RPM_TOP/SPECS/siginak-portal.spec"
cp "$RPM_TOP/RPMS/x86_64/${APP_NAME}-${VER}-1.x86_64.rpm" "$OUT/${APP_NAME}-${VER}-1.x86_64.rpm"

echo "=== [4/6] Evrensel Linux AppImage ==="
APPDIR="/build/SIGINAK_PORTAL.AppDir"
rm -rf "$APPDIR" /build/root.sqsh
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps" "$APPDIR/usr/share/icons/hicolor/scalable/apps"
cp "$BIN_PORTAL" "$APPDIR/usr/bin/siginak-portal"
cp "$BIN_MAP" "$APPDIR/usr/bin/acil-harita"
chmod 755 "$APPDIR/usr/bin/siginak-portal" "$APPDIR/usr/bin/acil-harita"
cp "$WORK/packaging/assets/siginak-portal.desktop" "$APPDIR/siginak-portal.desktop"
cp "$WORK/packaging/assets/siginak-portal.desktop" "$APPDIR/usr/share/applications/siginak-portal.desktop"
cp "$WORK/packaging/assets/siginak-portal.png" "$APPDIR/siginak-portal.png"
cp "$WORK/packaging/assets/siginak-portal.png" "$APPDIR/.DirIcon"
cp "$WORK/packaging/assets/siginak-portal.svg" "$APPDIR/siginak-portal.svg"
cp "$WORK/packaging/assets/siginak-portal.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/siginak-portal.png"
cp "$WORK/packaging/assets/siginak-portal.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/siginak-portal.svg"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
if [ -n "${APPIMAGE:-}" ] && [ -z "${SIGINAK_USB_ROOT:-}" ]; then
  APPDIR_PARENT="$(dirname "$APPIMAGE")"
  if [ -d "$APPDIR_PARENT/01_KIWIX_ZIM_ARSIVI" ] || [ -d "$APPDIR_PARENT/02_HARITALAR_VE_POI" ] || [ -f "$APPDIR_PARENT/SIGINAK_DISK.json" ]; then
    export SIGINAK_USB_ROOT="$APPDIR_PARENT"
  fi
fi
exec "$HERE/usr/bin/siginak-portal" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

mksquashfs "$APPDIR" /build/root.sqsh -root-owned -noappend -comp gzip
cat /opt/appimage/runtime-x86_64 /build/root.sqsh > "$OUT/SIGINAK_PORTAL-${VER}-x86_64.AppImage"
chmod 755 "$OUT/SIGINAK_PORTAL-${VER}-x86_64.AppImage"

echo "=== [5/6] Evrensel Linux Portable Tarball ==="
TAR_DIR="/build/tar/siginak-portal-${VER}-linux-x86_64"
rm -rf "$TAR_DIR"
mkdir -p "$TAR_DIR"
cp "$BIN_PORTAL" "$TAR_DIR/SIGINAK_LINUX"
cp "$BIN_MAP" "$TAR_DIR/ACIL_HARITA_LINUX"
cp "$WORK/packaging/assets/siginak-portal.desktop" "$TAR_DIR/"
cp "$WORK/packaging/assets/acil-harita.desktop" "$TAR_DIR/"
cp "$WORK/packaging/assets/siginak-portal.svg" "$TAR_DIR/"
cp "$WORK/packaging/assets/KURULUM_OKU.txt" "$TAR_DIR/"
chmod 755 "$TAR_DIR/SIGINAK_LINUX" "$TAR_DIR/ACIL_HARITA_LINUX"
tar -C /build/tar -czf "$OUT/siginak-portal-${VER}-linux-x86_64.tar.gz" "siginak-portal-${VER}-linux-x86_64"

echo "=== [6/6] Windows x86_64 (.exe + NSIS Kurulum + Portable ZIP) ==="
export XWIN_CACHE_DIR=/xwin-cache
export CARGO_TARGET_DIR=/build/target-win
RUST_LLD_BIN="/usr/local/rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"
if [ -x "$RUST_LLD_BIN" ]; then
  mkdir -p /tmp/rust-lld-win
  ln -sf "$RUST_LLD_BIN" /tmp/rust-lld-win/lld-link
  export PATH="/tmp/rust-lld-win:$PATH"
fi
export RUSTFLAGS="-C target-feature=+crt-static -C link-arg=/DEBUG:NONE -C link-arg=/DYNAMICBASE -C link-arg=/HIGHENTROPYVA -C link-arg=/NXCOMPAT -C link-arg=/RELEASE"
cargo xwin build --release --target x86_64-pc-windows-msvc --manifest-path "$WORK/siginak-app/Cargo.toml"
cargo xwin build --release --target x86_64-pc-windows-msvc --manifest-path "$WORK/acil-harita-app/Cargo.toml"
unset RUSTFLAGS

cp /build/target-win/x86_64-pc-windows-msvc/release/siginak-app.exe "$OUT/SIGINAK_WINDOWS.exe"
cp /build/target-win/x86_64-pc-windows-msvc/release/acil-harita.exe "$OUT/ACIL_HARITA_WINDOWS.exe"

WIN_ZIP_DIR="/build/winzip/siginak-portal-${VER}-win64"
rm -rf "$WIN_ZIP_DIR"
mkdir -p "$WIN_ZIP_DIR"
cp "$OUT/SIGINAK_WINDOWS.exe" "$OUT/ACIL_HARITA_WINDOWS.exe" "$WORK/packaging/assets/KURULUM_OKU.txt" "$WIN_ZIP_DIR/"
(cd /build/winzip && zip -9 -r "$OUT/siginak-portal-${VER}-win64-portable.zip" "siginak-portal-${VER}-win64")

makensis -V2 "$WORK/packaging/installer.nsi"
python3 - <<'PY'
import struct, pathlib
f = pathlib.Path("/out/SIGINAK_PORTAL-2.0.0-win64-setup.exe")
d = bytearray(f.read_bytes())
e = struct.unpack_from("<I", d, 0x3C)[0]
opt = e + 24
ns = struct.unpack_from("<H", d, e + 6)[0]
opt_sz = struct.unpack_from("<H", d, e + 20)[0]
magic = struct.unpack_from("<H", d, opt)[0]
dd_off = opt + (112 if magic == 0x20b else 96)
so = opt + opt_sz
for i in range(ns):
    sn = d[so + 40*i : so + 40*i + 8].rstrip(b"\x00")
    if sn == b".reloc":
        va = struct.unpack_from("<I", d, so + 40*i + 12)[0]
        struct.pack_into("<I", d, dd_off + 40, va)
        break
dc = struct.unpack_from("<H", d, opt + 70)[0]
struct.pack_into("<H", d, opt + 70, dc & ~0x0060)
f.write_bytes(d)
PY

if [ -n "${HOST_UID:-}" ] && [ -n "${HOST_GID:-}" ]; then
  chown -R "${HOST_UID}:${HOST_GID}" "$OUT"
fi

echo "=== CONTAINER PACKAGING COMPLETE ==="
ls -lh "$OUT"

