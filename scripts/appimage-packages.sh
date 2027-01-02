#!/usr/bin/env bash
# Lists the Ubuntu packages whose files the AppImage carries, one line each:
#   <source package> <source version> <binary package>
# and checks that the AppImage has the license texts of all of them. The list
# is what scripts/appimage-sources.sh collects the source of: most of these
# libraries are under the LGPL or the GPL, which require it.
#
# Runs inside the build image (packaging/release/Dockerfile), from
# scripts/build-release.sh: the packages are the ones installed there.
#
# Usage: scripts/appimage-packages.sh <file.AppImage> >list
set -euo pipefail

appimage=$(realpath "${1:?usage: $0 <file.AppImage>}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
"$appimage" --appimage-extract >/dev/null

# Everything that is not Ikebox's, AppImage's (the runtime, AppRun and the
# hook of the GTK plugin) or a cache written while packaging.
find squashfs-root/usr -type f -printf '%P\n' |
    grep -vE '^(bin/ikebox$|lib/ikebox/|share/(doc|common-licenses)/|share/(applications|icons)/.*ikebox)' |
    grep -vE '(^|/)(loaders|immodules|giomodule)\.cache$|/gschemas\.compiled$' | sort >files

# dpkg knows the path a file had when it was installed; linuxdeploy moves
# libraries around and changes their RPATH, so the name is what is left.
sed 's#.*/#*/#' files | sort -u >patterns
xargs -a patterns -d '\n' dpkg-query -S 2>missing | grep -v '^diversion ' >owners || true
if [[ -s missing ]]; then
    echo "files in the AppImage that no Ubuntu package of the image has:" >&2
    cat missing >&2
    exit 1
fi
# shellcheck disable=SC2016 # dpkg-query's own fields
sed 's/: .*//; s/, /\n/g' owners | sort -u |
    xargs -d '\n' dpkg-query -W -f '${source:Package} ${source:Version} ${Package}\n' | sort -u >list

# The same source, the same copyright file: one of its packages is enough.
awk '{ print $1 }' list | sort -u | while read -r source; do
    found=""
    while read -r package; do
        [[ ! -s squashfs-root/usr/share/doc/$package/copyright ]] || found=1
    done < <(awk -v s="$source" '$1 == s { print $3 }' list)
    [[ -n $found ]] || awk -v s="$source" '$1 == s { print $3; exit }' list
done >without-license
if [[ -s without-license ]]; then
    echo "no license text in the AppImage for these packages; add them to" >&2
    echo "scripts/stage-licenses.sh (appimage_packages):" >&2
    cat without-license >&2
    exit 1
fi
cat list
