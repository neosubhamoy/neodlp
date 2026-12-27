# Maintainer: Subhamoy Biswas <hey@neosubhamoy.com>
pkgname=neodlp
pkgver=0.4.6
pkgrel=2
pkgdesc="Modern video/audio downloader based on yt-dlp with browser integration"
arch=('x86_64' 'aarch64')
url="https://github.com/neosubhamoy/neodlp"
license=('MIT')
depends=('cairo' 'desktop-file-utils' 'gdk-pixbuf2' 'glib2' 'gtk3' 'hicolor-icon-theme' 'libsoup' 'pango' 'webkit2gtk-4.1' 'libappindicator-gtk3' 'ffmpeg' 'deno' 'aria2' 'gst-plugins-base' 'gst-plugins-good' 'gst-plugins-bad' 'gst-libav' 'gst-plugin-pipewire')
makedepends=('curl' 'jq')
provides=('yt-dlp')
conflicts=('yt-dlp')
options=('!strip' '!emptydirs')
install=${pkgname}.install

pkgver() {
  # Get the latest release info using GitHub API
  local latest_tag=$(curl -s "https://api.github.com/repos/neosubhamoy/neodlp/releases/latest" | jq -r '.tag_name')
  
  # Extract version number from tag (remove the leading 'v' and any suffix after '-')
  # This will work with formats like v0.1.0, v0.1.0-beta, v1.0.0-stable, etc.
  echo "$latest_tag" | sed -E 's/^v([0-9]+\.[0-9]+\.[0-9]+)(-.*)?$/\1/'
}

prepare() {
  cd "$srcdir"
  mkdir -p extracted
  
  # Extract the appropriate .deb file based on architecture
  case "$CARCH" in
    x86_64)
      ar x "NeoDLP_${pkgver}_amd64.deb"
      ;;
    aarch64)
      ar x "NeoDLP_${pkgver}_arm64.deb"
      ;;
  esac
}

package() {
  tar -xf "$srcdir/data.tar.gz" -C "${pkgdir}"
  rm -rf "${pkgdir}/usr/bin/deno"
}

source_x86_64=("NeoDLP_${pkgver}_amd64.deb::${url}/releases/download/v$pkgver/NeoDLP_${pkgver}_amd64.deb")
sha256sums_x86_64=('936346dbfe32509d8deaffe2445e4d8b01f6c90627a04c9771db1356793bb9df')
source_aarch64=("NeoDLP_${pkgver}_arm64.deb::${url}/releases/download/v$pkgver/NeoDLP_${pkgver}_arm64.deb")
sha256sums_aarch64=('9f0384d3084c2fb113efc16338b8926becda2b2c67e78cf0958e48d12f096400')