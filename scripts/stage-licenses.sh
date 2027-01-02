#!/usr/bin/env bash
# Prepares the license folder that goes into every package (release builds,
# src-tauri/tauri.release.conf.json), installed as /usr/lib/ikebox/
# licenses (inside the AppImage too):
#   LICENSE                     the project's license (GPL-3.0-or-later)
#   THIRD_PARTY_NOTICES.md      what is distributed, and where its source is
#   THIRD_PARTY_LICENSES.txt    texts of the crates and npm packages compiled
#                               into the app, the CLI and the helper
#   engine/                     strongSwan, OpenSSL and musl texts, taken from
#                               the staged engine (the one being shipped)
# and, for the AppImage alone, target/appimage-licenses/ (installed in its
# /usr/share, where the notices of Ubuntu's packages refer to):
#   common-licenses/            the GPL, LGPL and other texts
#   doc/<package>/copyright     of the packages linuxdeploy forgets
#   doc/appimage-runtime/       AppImage's runtime and launcher
# Runs after scripts/stage-network-component.sh.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out="$repo/target/licenses"
engine="$repo/target/network-component/engine.tar.gz"

[[ -f $engine ]] || {
    echo "error: $engine not found; run scripts/stage-network-component.sh first" >&2
    exit 1
}

cd "$repo"
rm -rf "$out"
install -d "$out/engine"
install -m 0644 LICENSE THIRD_PARTY_NOTICES.md "$out/"
node scripts/third-party-licenses.mjs "$out/THIRD_PARTY_LICENSES.txt"
tar -xzf "$engine" -C "$out/engine" --strip-components=5 --no-same-owner \
    opt/ikebox/engine/share/licenses
[[ -n $(find "$out/engine" -type f -print -quit) ]] || {
    echo "error: the engine carries no license texts" >&2
    exit 1
}
echo "licenses staged in $out"

# linuxdeploy copies the copyright file of the libraries it deploys itself,
# but not of the modules and data its GTK plugin adds, nor of some libraries.
# scripts/appimage-packages.sh fails the release build if one is missing here.
appimage_packages=(
    dconf-gsettings-backend gir1.2-ayatanaappindicator3-0.1 gir1.2-dazzle-1.0
    gir1.2-freedesktop gir1.2-json-1.0 gir1.2-polkit-1.0 glib-networking
    gsettings-desktop-schemas libbz2-1.0 libcap2 libdbus-1-3 libkeyutils1
    liblzma5 libpcre3 libselinux1
)
appimage="$repo/target/appimage-licenses"
rm -rf "$appimage"
install -d "$appimage/common-licenses" "$appimage/doc/appimage-runtime"
install -m 0644 packaging/release/appimage-runtime-notices.txt \
    "$appimage/doc/appimage-runtime/copyright"
if [[ -d /usr/share/common-licenses ]]; then
    cp -rL /usr/share/common-licenses/. "$appimage/common-licenses/"
else
    install -m 0644 LICENSE "$appimage/common-licenses/GPL-3"
    echo "warning: not a Debian or Ubuntu system: an AppImage built here lacks license texts" >&2
fi
for package in "${appimage_packages[@]}"; do
    [[ -f /usr/share/doc/$package/copyright ]] || continue
    install -D -m 0644 "/usr/share/doc/$package/copyright" "$appimage/doc/$package/copyright"
done
echo "AppImage licenses staged in $appimage"
