# Build environment for the release packages (AppImage, deb and rpm).
#
# Ubuntu 22.04 (glibc 2.35), the same base as the engine builder: the AppImage
# runs on distributions with the same or a newer glibc, and the .deb declares
# the libraries with their Ubuntu/Debian names (e.g. libayatana-appindicator3-1).
# Used by scripts/build-release.sh; CI will use the same path.
FROM ubuntu:22.04@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb

ARG RUST_VERSION=1.100.0
# Every download below is pinned by SHA-256 here (audit P4), not checked
# against a sum fetched from the same server. To update one, change the
# version and its hash together, in their own commit.
ARG RUSTUP_VERSION=1.29.3
ARG RUSTUP_SHA256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
ARG NODE_VERSION=24.18.0
# From SHASUMS256.txt, whose GPG signature was checked when pinning
# (Node.js releaser key C82FA3AE1CBEDC6BE46B9360C43CEC45C17AB93C).
ARG NODE_SHA256=55aa7153f9d88f28d765fcdad5ae6945b5c0f98a36881703817e4c450fa76742

ENV DEBIAN_FRONTEND=noninteractive
# The upgrade is for what the pinned base image already has: some of it goes
# into the AppImage (krb5, for one), and would stay without Ubuntu's security
# updates until the digest above changed.
RUN apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends \
        build-essential ca-certificates cpio curl file git pkg-config rpm2cpio xz-utils \
        libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
        libxdo-dev libssl-dev libdbus-1-dev \
    && rm -rf /var/lib/apt/lists/*

# Rust: a fixed rustup-init release, checked against the pinned hash.
RUN set -eu; \
    base="https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/x86_64-unknown-linux-gnu"; \
    curl --proto '=https' --tlsv1.2 -fsSLO "$base/rustup-init"; \
    echo "$RUSTUP_SHA256  rustup-init" | sha256sum -c -; \
    chmod +x rustup-init; \
    ./rustup-init -y --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" \
        --component rustfmt --component clippy; \
    rm rustup-init
ENV PATH=/root/.cargo/bin:$PATH

# Node.js: the official tarball, checked against the pinned hash.
RUN set -eu; \
    base="https://nodejs.org/dist/v$NODE_VERSION"; \
    file="node-v$NODE_VERSION-linux-x64.tar.xz"; \
    curl --proto '=https' --tlsv1.2 -fsSLO "$base/$file"; \
    echo "$NODE_SHA256  $file" | sha256sum -c -; \
    tar -xJf "$file" -C /usr/local --strip-components=1 --no-same-owner; \
    rm "$file"; \
    node --version

# AppImage tools. Left to itself, Tauri downloads them on the first
# bundle, unpinned, one of them from linuxdeploy-plugin-appimage's moving
# "continuous" tag, whose file changes and breaks a pinned hash: here it
# comes from that project's latest dated release instead. They are placed
# in Tauri's cache here, under the names the Tauri CLI looks for, so it
# never downloads them; build-release.sh fails if the cache holds anything
# else after the bundle. The linuxdeploy version (07333c6) is the one
# hard-coded in the Tauri CLI: when an update of @tauri-apps/cli changes
# it, the bundle downloads a new file and that check stops the build.
# @tauri-apps/cli stays at 2.12.6 for now: 2.13.0 looks for these tools in
# other folders, and adds to the deb and the rpm a prebuilt GStreamer plugin
# for audio and video, which Ikebox does not play.
# Tauri zeroes the AppImage magic bytes (offset 8) of linuxdeploy after
# downloading it, so it can run in a container without binfmt; the same is
# done here, and the result is checked too.
ARG TAURI_TOOLS=/root/.cache/tauri
RUN set -eu; \
    mkdir -p "$TAURI_TOOLS"; cd "$TAURI_TOOLS"; \
    fetch() { curl --proto '=https' --tlsv1.2 -fsSL -o "$1" "$2"; echo "$3  $1" | sha256sum -c -; }; \
    fetch linuxdeploy-07333c6-x86_64.AppImage \
        https://github.com/tauri-apps/binary-releases/releases/download/linuxdeploy-07333c6/linuxdeploy-x86_64.AppImage \
        36a2d7e274d12e1050d0e9ecfe11d339ed54720b2bec464c286d53f8b07f5c62; \
    fetch AppRun-x86_64 \
        https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64 \
        f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f; \
    fetch linuxdeploy-plugin-appimage.AppImage \
        https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-appimage-x86_64.AppImage \
        992d502a248e14ab185448ddf6f6e7d25558cb84d4623c354c3af350c25fccb3; \
    printf '\0\0\0' | dd of=linuxdeploy-07333c6-x86_64.AppImage bs=1 seek=8 conv=notrunc status=none; \
    echo "bd9521cd5ff3ca351fecb78cd9b236a4e37b3621014ac05cac0c2d767ffa0474  linuxdeploy-07333c6-x86_64.AppImage" | sha256sum -c -; \
    chmod 0755 ./*; \
    sha256sum ./* >/etc/ikebox-tauri-tools.sha256

# The runtime: the executable at the start of the AppImage that mounts the
# rest. Left to itself, the plugin above downloads it at every bundle from a
# moving "continuous" tag; here it is a dated release, and build-release.sh
# checks that it is the one used. Its GPG signature was checked when pinning
# (AppImage type 2 runtime, key 570C77ACEA40C0F1B758902CBF96CCA56490F695).
# When it changes, update packaging/release/appimage-runtime-notices.txt and
# the sources in scripts/appimage-sources.sh.
ENV LDAI_RUNTIME_FILE=/opt/appimage-runtime/runtime-x86_64
RUN set -eu; \
    mkdir -p /opt/appimage-runtime; \
    curl --proto '=https' --tlsv1.2 -fsSL -o "$LDAI_RUNTIME_FILE" \
        https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64; \
    echo "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  $LDAI_RUNTIME_FILE" | sha256sum -c -; \
    chmod 0755 "$LDAI_RUNTIME_FILE"

# linuxdeploy (used by Tauri for the AppImage) is an AppImage itself: without
# FUSE in the container, it extracts itself and runs.
ENV APPIMAGE_EXTRACT_AND_RUN=1
WORKDIR /build
