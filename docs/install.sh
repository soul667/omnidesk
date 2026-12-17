#!/usr/bin/env sh
# OmniDesk One-Line Installer (Ubuntu/Debian .deb, Fedora/RHEL .rpm, Universal Linux & macOS)
# Usage: curl -fsSL https://soul667.github.io/omnidesk/install.sh | sh
set -eu

REPO="soul667/omnidesk"
OS="$(uname -s)"
ARCH="$(uname -m)"

SUDO=""
if [ "$(id -u)" -ne 0 ] && command -v sudo >/dev/null 2>&1; then
  SUDO="sudo"
fi

echo "==> Detecting latest OmniDesk release from github.com/${REPO} ..."
TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" | grep '"tag_name"' | head -n 1 | sed -E 's/.*"([^"]+)".*/\1/')"
if [ -z "$TAG" ]; then
  TAG="v0.2.0"
fi
VER="${TAG#v}"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

if [ "$OS" = "Linux" ] && [ "$ARCH" = "x86_64" ]; then
  if command -v dpkg >/dev/null 2>&1; then
    DEB_FILE="$TMP_DIR/omnidesk_${VER}_amd64.deb"
    echo "==> Downloading Debian/Ubuntu package omnidesk_${VER}_amd64.deb ..."
    curl -fL "${BASE_URL}/omnidesk_${VER}_amd64.deb" -o "$DEB_FILE"
    $SUDO dpkg -i "$DEB_FILE" || $SUDO apt-get install -f -y
    echo "==> OmniDesk ${TAG} installed! Run 'omnidesk' (or 'systemctl --user enable --now omnidesk') and open http://127.0.0.1:9870"
    exit 0
  elif command -v rpm >/dev/null 2>&1; then
    RPM_FILE="$TMP_DIR/omnidesk-${VER}-1.x86_64.rpm"
    echo "==> Downloading RPM package omnidesk-${VER}-1.x86_64.rpm ..."
    curl -fL "${BASE_URL}/omnidesk-${VER}-1.x86_64.rpm" -o "$RPM_FILE"
    $SUDO rpm -Uvh --replacepkgs "$RPM_FILE"
    echo "==> OmniDesk ${TAG} installed! Run 'omnidesk' and open http://127.0.0.1:9870"
    exit 0
  else
    TAR_FILE="$TMP_DIR/omnidesk.tar.gz"
    echo "==> Downloading portable Linux x86_64 bundle ..."
    curl -fL "${BASE_URL}/omnidesk-${TAG}-x86_64-unknown-linux-gnu.tar.gz" -o "$TAR_FILE"
    tar -xzf "$TAR_FILE" -C "$TMP_DIR"
    sh "$TMP_DIR/omnidesk-${TAG}-x86_64-unknown-linux-gnu/install-local.sh"
    exit 0
  fi
elif [ "$OS" = "Darwin" ]; then
  TAR_FILE="$TMP_DIR/omnidesk-macos.tar.gz"
  echo "==> Downloading macOS Apple Silicon bundle ..."
  curl -fL "${BASE_URL}/omnidesk-${TAG}-aarch64-apple-darwin.tar.gz" -o "$TAR_FILE"
  tar -xzf "$TAR_FILE" -C "$TMP_DIR"
  $SUDO install -d /usr/local/bin /usr/local/share/omnidesk/plugins
  $SUDO install -m 0755 "$TMP_DIR/omnidesk-${TAG}-aarch64-apple-darwin/omnidesk" /usr/local/bin/omnidesk
  $SUDO install -m 0644 "$TMP_DIR/omnidesk-${TAG}-aarch64-apple-darwin"/plugins/*.wat /usr/local/share/omnidesk/plugins/
  echo "==> OmniDesk ${TAG} installed to /usr/local/bin/omnidesk! Run 'omnidesk' and open http://127.0.0.1:9870"
  exit 0
else
  echo "Pre-built installer for ${OS}/${ARCH} not matched; grab packages at https://github.com/${REPO}/releases"
  exit 1
fi
