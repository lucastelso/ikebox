#!/usr/bin/env bash
# Builds the corresponding-source archive of what the release packages
# distribute in binary form under the GPL: the embedded
# strongSwan (GPL-2.0-or-later) with the project's patches, and OpenSSL
# (Apache-2.0) and musl (MIT), linked statically into it (ADR-0027). It is
# attached to the release next to the packages (the project's own source is
# the tagged repository itself).
#
# Every download is checked against a hash recorded in the repository:
# native-engine/versions.txt (strongSwan) and native-engine/licenses/README.md
# (OpenSSL and musl). Alpine's packaging of both (APKBUILD and patches)
# comes from fixed commits of aports, whose hash git checks.
#
# The engine's builder follows Alpine's security revisions, so these versions
# move without a change here: they are compared with the BUILDINFO of the
# engine that was built, and a difference is an error.
#
# Usage: scripts/release-sources.sh <version>
#   → target/release-sources/<version>/ikebox-<version>-sources.tar
#        scripts/release-sources.sh --check     only compares with the engine
set -euo pipefail

readonly OPENSSL_VERSION=3.5.10
readonly OPENSSL_REL=r0
readonly OPENSSL_SHA256=809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
readonly MUSL_VERSION=1.2.6
readonly MUSL_REL=r5
readonly MUSL_SHA256=d585fd3b613c66151fc3249e8ed44f77020cb5e6c1e635a616d3f9f82460512a
# aports (3.24-stable) commits of those two packages, fetched from Alpine's
# mirror on GitHub: its own GitLab may refuse CI computers.
readonly APORTS=https://github.com/alpinelinux/aports
readonly APORTS_OPENSSL=cfb6d6707229d0229667025f983ba271d3c02bec
readonly APORTS_MUSL=440576dfec0247bbf8648a7403ee55780f5d821d

version=${1:?usage: $0 <version> | --check}
[[ $version == --check || $version =~ ^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$ ]] || {
    echo "error: invalid version: $version" >&2
    exit 1
}
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
read -r ss_version ss_path ss_sha < <(grep -vE '^\s*(#|$)' "$repo/native-engine/versions.txt" | head -n 1)

# What the engine links, against what this script collects.
engine="$repo/native-engine/dist/ikebox-engine-$ss_version-x86_64.tar.gz"
[[ -f $engine ]] || {
    echo "error: no engine to compare with: build it first (native-engine/build.sh)" >&2
    exit 1
}
buildinfo=$(tar -xzOf "$engine" opt/ikebox/engine/BUILDINFO)
built() { sed -n "s/^$1=\([^ ]*\).*/\1/p" <<<"$buildinfo"; }
for pair in "openssl $OPENSSL_VERSION-$OPENSSL_REL" "musl $MUSL_VERSION-$MUSL_REL"; do
    read -r lib recorded <<<"$pair"
    [[ $(built "$lib") == "$recorded" ]] || {
        echo "error: the engine has $lib $(built "$lib"), but the sources recorded here are $recorded:" >&2
        echo "  update the version, the hash and the aports commit in scripts/release-sources.sh," >&2
        echo "  native-engine/licenses/ and THIRD_PARTY_NOTICES.md" >&2
        exit 1
    }
done
if [[ $version == --check ]]; then
    echo "the recorded sources match the engine: OpenSSL $(built openssl), musl $(built musl)"
    exit 0
fi

out="$repo/target/release-sources/$version"
name="ikebox-$version-sources"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dir="$work/$name"
mkdir -p "$dir/patches" "$dir/alpine"

fetch() { # fetch <file> <url> [sha256]
    curl --proto '=https' --tlsv1.2 -fsSL --retry 4 --retry-all-errors -o "$dir/$1" "$2" || {
        echo "error: could not download $2" >&2
        exit 1
    }
    if [[ -n ${3:-} ]]; then
        echo "$3  $dir/$1" | sha256sum -c --quiet - || {
            echo "error: $1 does not match the recorded SHA-256" >&2
            exit 1
        }
    fi
}

fetch "strongswan-$ss_version.tar.bz2" \
    "https://download.strongswan.org${ss_path}strongswan-$ss_version.tar.bz2" "$ss_sha"
fetch "strongswan-$ss_version.tar.bz2.sig" \
    "https://download.strongswan.org${ss_path}strongswan-$ss_version.tar.bz2.sig"
cp "$repo"/native-engine/patches/*.patch "$dir/patches/"
cp "$repo/native-engine/build/build-strongswan.sh" "$dir/"

ossl="https://github.com/openssl/openssl/releases/download/openssl-$OPENSSL_VERSION"
fetch "openssl-$OPENSSL_VERSION.tar.gz" "$ossl/openssl-$OPENSSL_VERSION.tar.gz" "$OPENSSL_SHA256"
fetch "openssl-$OPENSSL_VERSION.tar.gz.asc" "$ossl/openssl-$OPENSSL_VERSION.tar.gz.asc"
fetch "musl-$MUSL_VERSION.tar.gz" "https://musl.libc.org/releases/musl-$MUSL_VERSION.tar.gz" "$MUSL_SHA256"
fetch "musl-$MUSL_VERSION.tar.gz.asc" "https://musl.libc.org/releases/musl-$MUSL_VERSION.tar.gz.asc"
# Only the two packages' files: the commit's trees, then the files asked for.
aports="$work/aports"
git init -q "$aports"
git -C "$aports" remote add origin "$APORTS"
for pkg in "openssl $APORTS_OPENSSL $OPENSSL_VERSION-$OPENSSL_REL" "musl $APORTS_MUSL $MUSL_VERSION-$MUSL_REL"; do
    read -r lib commit recorded <<<"$pkg"
    git -C "$aports" fetch -q --depth 1 --filter=blob:none origin "$commit"
    found=$(git -C "$aports" show "$commit:main/$lib/APKBUILD" |
        sed -n 's/^pkgver=//p; s/^pkgrel=/-r/p' | tr -d '\n')
    [[ $found == "$recorded" ]] || {
        echo "error: aports commit $commit has $lib $found, not $recorded" >&2
        exit 1
    }
    git -C "$aports" archive --format=tar.gz --prefix="aports-$lib-$commit/" \
        -o "$dir/alpine/aports-$lib-$commit.tar.gz" "$commit" "main/$lib"
done

cat >"$dir/README.txt" <<README
Corresponding source of the third-party code in Ikebox $version

The packages of Ikebox $version carry a compiled strongSwan
(GPL-2.0-or-later), statically linked with OpenSSL (Apache-2.0) and musl
(MIT). This archive holds their source:

  strongswan-$ss_version.tar.bz2 (+ .sig)   official release, SHA-256 $ss_sha
  patches/                           Ikebox's changes to strongSwan
  build-strongswan.sh                how it is configured and built
  openssl-$OPENSSL_VERSION.tar.gz (+ .asc)    official release
  musl-$MUSL_VERSION.tar.gz (+ .asc)          official release
  alpine/                            Alpine's packaging of OpenSSL and musl
                                     (aports commits $APORTS_OPENSSL
                                     and $APORTS_MUSL)

To rebuild the engine as shipped, use native-engine/build.sh from the
Ikebox repository at tag v$version. See THIRD_PARTY_NOTICES.md there.
README

mkdir -p "$out"
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -C "$work" -cf "$out/$name.tar" "$name"
(cd "$out" && sha256sum "$name.tar" >"$name.tar.sha256")
echo "corresponding source: $out/$name.tar"
