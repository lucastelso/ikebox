#!/usr/bin/env bash
# Builds the corresponding-source archive of what the AppImage bundles besides
# Ikebox: the Ubuntu packages its libraries come from (GTK, WebKitGTK and the
# rest, most of them under the LGPL or the GPL) and the AppImage runtime, which
# has libfuse (LGPL-2.1) linked statically. It is attached to the release next
# to the packages and to the engine's sources (scripts/release-sources.sh).
# The .deb and the .rpm use the distribution's own libraries and need none of
# this.
#
# The list of packages is the one scripts/build-release.sh wrote for that
# AppImage. The sources come from Ubuntu's archive, in the same versions, and
# apt checks them against its signed indexes. Ubuntu keeps only the latest
# update of each package there: collect them right after building.
#
# Usage: scripts/appimage-sources.sh <version> <appimage-packages.txt>
#   → target/release-sources/<version>/ikebox-<version>-appimage-sources.tar
set -euo pipefail

# The runtime pinned in packaging/release/Dockerfile, and what its
# scripts/common/install-dependencies.sh compiles into it.
readonly RUNTIME_REPO=https://github.com/AppImage/type2-runtime
readonly RUNTIME_COMMIT=dd6cebedcbddde9c82f89b011e8e1d40b6e43868
readonly LIBFUSE_VERSION=3.15.0
readonly LIBFUSE_SHA256=70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0
readonly SQUASHFUSE_VERSION=0.5.2
readonly SQUASHFUSE_SHA256=db0238c5981dabbd80ee09ae15387f390091668ca060a7bc38047912491443d3

version=${1:?usage: $0 <version> <appimage-packages.txt>}
list=$(realpath "${2:?usage: $0 <version> <appimage-packages.txt>}")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$ ]] || {
    echo "error: invalid version: $version" >&2
    exit 1
}
[[ -s $list ]] || {
    echo "error: empty list: $list" >&2
    exit 1
}
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
base=$(sed -n 's/^FROM \(ubuntu:[^ ]*\)$/\1/p' "$repo/packaging/release/Dockerfile")
[[ -n $base ]] || {
    echo "error: no ubuntu base image in packaging/release/Dockerfile" >&2
    exit 1
}
out="$repo/target/release-sources/$version"
name="ikebox-$version-appimage-sources"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dir="$work/$name"
mkdir -p "$dir/ubuntu" "$dir/runtime"

fetch() { # fetch <file> <url> <sha256>
    curl --proto '=https' --tlsv1.2 -fsSL --retry 4 --retry-all-errors -o "$dir/runtime/$1" "$2" || {
        echo "error: could not download $2" >&2
        exit 1
    }
    echo "$3  $dir/runtime/$1" | sha256sum -c --quiet - || {
        echo "error: $1 does not match the recorded SHA-256" >&2
        exit 1
    }
}
fetch "fuse-$LIBFUSE_VERSION.tar.xz" \
    "https://github.com/libfuse/libfuse/releases/download/fuse-$LIBFUSE_VERSION/fuse-$LIBFUSE_VERSION.tar.xz" \
    "$LIBFUSE_SHA256"
fetch "squashfuse-$SQUASHFUSE_VERSION.tar.gz" \
    "https://github.com/vasi/squashfuse/archive/$SQUASHFUSE_VERSION.tar.gz" "$SQUASHFUSE_SHA256"
# By commit, so git checks the content.
git init -q "$work/runtime"
git -C "$work/runtime" fetch -q --depth 1 "$RUNTIME_REPO" "$RUNTIME_COMMIT"
git -C "$work/runtime" archive --format=tar.gz --prefix="type2-runtime-$RUNTIME_COMMIT/" \
    -o "$dir/runtime/type2-runtime-$RUNTIME_COMMIT.tar.gz" "$RUNTIME_COMMIT"

# "name=version", each source once.
awk '{ print $1 "=" $2 }' "$list" | sort -u >"$work/sources"
echo "downloading the source of $(wc -l <"$work/sources") Ubuntu packages"
docker run --rm -v "$work/sources:/sources:ro" -v "$dir/ubuntu:/out" \
    -e "HOST_UID=$(id -u)" -e "HOST_GID=$(id -g)" "$base" bash -euo pipefail -c '
        sed -n "s/^deb /deb-src /p" /etc/apt/sources.list >/etc/apt/sources.list.d/sources.list
        printf "Acquire::Retries \"5\";\nAPT::Sandbox::User \"root\";\n" >/etc/apt/apt.conf.d/90sources
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends dpkg-dev >/dev/null
        cd /out
        mapfile -t wanted </sources
        apt-get source -qq --download-only --only-source "${wanted[@]}"
        chown -R "$HOST_UID:$HOST_GID" /out
    ' || {
    echo "error: Ubuntu's archive does not have all of these versions: if it moved on since the" >&2
    echo "  AppImage was built, build it again with a new image (docker build --no-cache)" >&2
    exit 1
}
# One .dsc per package, with the version asked for.
while IFS='=' read -r source wanted; do
    grep -lx "Source: $source" "$dir"/ubuntu/*.dsc | xargs -r grep -qx "Version: $wanted" || {
        echo "error: the source of $source $wanted was not downloaded" >&2
        exit 1
    }
done <"$work/sources"
cp "$list" "$dir/packages.txt"

cat >"$dir/README.txt" <<README
Corresponding source of the libraries in the Ikebox $version AppImage

ikebox_${version}_amd64.AppImage carries libraries of Ubuntu 22.04, unmodified
except for their search path (RPATH), and the AppImage runtime. This archive
holds their source:

  packages.txt    the packages: source, version, binary package
  ubuntu/         their source packages, as Ubuntu publishes them. To rebuild
                  one: dpkg-source -x <file>.dsc, then dpkg-buildpackage
  runtime/        the runtime (type2-runtime), and the libfuse and squashfuse
                  that it links statically. scripts/docker/build-with-docker.sh
                  in it builds the runtime, with your own libfuse if you want

To use another build of a library, extract the AppImage
(--appimage-extract), replace the file in usr/lib, and run AppRun or pack it
again with appimagetool. The engine's source is in ikebox-$version-sources.tar,
and Ikebox's own at tag v$version of https://github.com/lucastelso/ikebox
README

mkdir -p "$out"
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -C "$work" -cf "$out/$name.tar" "$name"
(cd "$out" && sha256sum "$name.tar" >"$name.tar.sha256")
echo "corresponding source: $out/$name.tar ($(du -h "$out/$name.tar" | cut -f1))"
