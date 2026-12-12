#!/usr/bin/env bash
set -euo pipefail

# Packages a pre-built Linux `omnidesk` binary + WASM `plugins/` into:
# 1. Debian/Ubuntu native `.deb` (`omnidesk_<ver>_<deb_arch>.deb`) with systemd user unit & desktop launcher
# 2. Portable Linux `.tar.gz` (`omnidesk-v<ver>-<rust_target>.tar.gz`) with `install-local.sh`
# 3. Fedora/RHEL/openSUSE `.rpm` (`omnidesk-<ver>-1.<rpm_arch>.rpm`) if `rpmbuild` is available

BIN_PATH="${1:?Usage: package-linux.sh <path/to/omnidesk> <version> <deb_arch> <rust_target> <out_dir>}"
VERSION="${2#v}"
DEB_ARCH="${3:-amd64}"
RUST_TARGET="${4:-x86_64-unknown-linux-gnu}"
OUT_DIR="$(mkdir -p "${5:-dist}" && cd "${5:-dist}" && pwd)"
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# ---------------------------------------------------------------------------
# 1. Build Debian / Ubuntu `.deb` Package
# ---------------------------------------------------------------------------
PKG_ROOT="$WORK/deb/omnidesk_${VERSION}_${DEB_ARCH}"
mkdir -p \
  "$PKG_ROOT/DEBIAN" \
  "$PKG_ROOT/usr/bin" \
  "$PKG_ROOT/usr/share/omnidesk/plugins" \
  "$PKG_ROOT/usr/lib/systemd/user" \
  "$PKG_ROOT/usr/share/applications"

install -m 0755 "$BIN_PATH" "$PKG_ROOT/usr/bin/omnidesk"
install -m 0644 "$REPO_ROOT"/plugins/*.wat "$PKG_ROOT/usr/share/omnidesk/plugins/"

cat > "$PKG_ROOT/usr/lib/systemd/user/omnidesk.service" <<'EOF'
[Unit]
Description=OmniDesk Multi-Monitor Remote Desktop & AI Plugin Microkernel
After=graphical-session.target network.target

[Service]
Type=simple
ExecStart=/usr/bin/omnidesk serve --bind 0.0.0.0:9870 --fps 60 --plugin-dir /usr/share/omnidesk/plugins
Restart=on-failure
RestartSec=2

[Install]
WantedBy=default.target
EOF
chmod 0644 "$PKG_ROOT/usr/lib/systemd/user/omnidesk.service"

cat > "$PKG_ROOT/usr/share/applications/omnidesk.desktop" <<'EOF'
[Desktop Entry]
Name=OmniDesk
Comment=Minimalist AI-Native Multi-Monitor Remote Desktop Engine
Exec=/usr/bin/omnidesk serve --bind 0.0.0.0:9870 --fps 60
Terminal=true
Type=Application
Categories=Network;RemoteAccess;Utility;
EOF
chmod 0644 "$PKG_ROOT/usr/share/applications/omnidesk.desktop"

INSTALLED_KB="$(du -sk "$PKG_ROOT/usr" | awk '{print $1}')"
cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: omnidesk
Version: ${VERSION}
Section: net
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: libc6, libxcb1, libxcb-randr0, libxcb-shm0, libxcb-xtest0
Recommends: xclip | xsel | wl-clipboard, x11-xserver-utils
Maintainer: OmniDesk Contributors <soul667@users.noreply.github.com>
Homepage: https://soul667.github.io/omnidesk/
Description: Minimalist AI-Native Multi-Monitor Remote Desktop Engine in Rust
 Zero-client browser 4:4:4 lossless multi-monitor remote desktop with 21
 hot-swappable native/WASM/AI plugins, Password + RFC 6238 2FA IP auto-whitelist,
 and /dev/shm zero-copy Seqlock AI frame ring.
EOF
chmod 0755 "$PKG_ROOT/DEBIAN"
chmod 0644 "$PKG_ROOT/DEBIAN/control"

DEB_OUT="$OUT_DIR/omnidesk_${VERSION}_${DEB_ARCH}.deb"
dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DEB_OUT"
echo "Built Debian package: $DEB_OUT"

# ---------------------------------------------------------------------------
# 2. Build Universal Portable `.tar.gz` Bundle
# ---------------------------------------------------------------------------
TAR_DIR="$WORK/tar/omnidesk-v${VERSION}-${RUST_TARGET}"
mkdir -p "$TAR_DIR/plugins"
install -m 0755 "$BIN_PATH" "$TAR_DIR/omnidesk"
install -m 0644 "$REPO_ROOT"/plugins/*.wat "$TAR_DIR/plugins/"
install -m 0644 "$REPO_ROOT/README.md" "$REPO_ROOT/LICENSE" "$TAR_DIR/"

cat > "$TAR_DIR/install-local.sh" <<'EOF'
#!/usr/bin/env sh
set -eu
DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
SUDO=""
if [ "$(id -u)" -ne 0 ]; then SUDO="sudo"; fi
$SUDO install -d /usr/local/bin /usr/share/omnidesk/plugins
$SUDO install -m 0755 "$DIR/omnidesk" /usr/local/bin/omnidesk
$SUDO install -m 0644 "$DIR"/plugins/*.wat /usr/share/omnidesk/plugins/
echo "Installed /usr/local/bin/omnidesk -> run 'omnidesk' and open http://127.0.0.1:9870"
EOF
chmod 0755 "$TAR_DIR/install-local.sh"

TAR_OUT="$OUT_DIR/omnidesk-v${VERSION}-${RUST_TARGET}.tar.gz"
tar -C "$WORK/tar" -czf "$TAR_OUT" "omnidesk-v${VERSION}-${RUST_TARGET}"
echo "Built portable tarball: $TAR_OUT"

# ---------------------------------------------------------------------------
# 3. Build Fedora / RHEL / openSUSE `.rpm` Package (when `rpmbuild` exists)
# ---------------------------------------------------------------------------
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_ARCH="x86_64"
  if [ "$DEB_ARCH" = "arm64" ]; then RPM_ARCH="aarch64"; fi
  RPM_TOP="$WORK/rpmbuild"
  mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
  ABS_BIN="$(cd "$(dirname "$BIN_PATH")" && pwd)/$(basename "$BIN_PATH")"

  cat > "$RPM_TOP/SPECS/omnidesk.spec" <<EOF
%global _build_id_links none
%define debug_package %{nil}
Name:           omnidesk
Version:        ${VERSION}
Release:        1
Summary:        Minimalist AI-Native Multi-Monitor Remote Desktop Engine
License:        MIT
URL:            https://soul667.github.io/omnidesk/
BuildArch:      ${RPM_ARCH}
AutoReqProv:    no

%description
Pure-Rust cross-platform multi-monitor remote desktop engine with 21 hot-swappable
native/WASM/AI plugins and zero-copy shared memory AI frame ring.

%install
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/omnidesk/plugins
mkdir -p %{buildroot}/usr/lib/systemd/user
install -m 0755 "${ABS_BIN}" %{buildroot}/usr/bin/omnidesk
install -m 0644 "${REPO_ROOT}"/plugins/*.wat %{buildroot}/usr/share/omnidesk/plugins/
install -m 0644 "${PKG_ROOT}/usr/lib/systemd/user/omnidesk.service" %{buildroot}/usr/lib/systemd/user/omnidesk.service

%files
/usr/bin/omnidesk
/usr/share/omnidesk/plugins/*
/usr/lib/systemd/user/omnidesk.service
EOF

  rpmbuild --define "_topdir $RPM_TOP" --target "$RPM_ARCH" -bb "$RPM_TOP/SPECS/omnidesk.spec"
  find "$RPM_TOP/RPMS" -name "*.rpm" -exec cp -v {} "$OUT_DIR/" \;
fi
