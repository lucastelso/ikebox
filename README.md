<p align="center"><img src="assets/logo.svg" width="96" alt=""></p>

# Ikebox — Sandboxed IPsec VPN client for Linux (legacy IKEv1 & IKEv2)

**[Português](README.pt-BR.md)** · English

**IKE** in a **box**: [strongSwan](https://www.strongswan.org/)'s IKE engine,
running in an isolated sandbox without root. Up to 0.9 the project was called
*IPsec Client*; updating from it keeps your profiles and stored credentials.

IPsec VPN client for **Linux**, built for **legacy** VPNs: IKEv1, aggressive
mode, group PSK + XAuth, old DH groups. It is the kind of corporate VPN that
today's Linux clients can no longer connect to.

It connects to **IKEv1** (aggressive or main mode, group PSK with XAuth,
with or without a FortiToken code, your certificate) and **IKEv2** (PSK,
username and password with EAP, your certificate in a file or on a
**smartcard or token**), with its own strongSwan inside: nothing to
configure in the system, no Docker. Profiles can be shared with colleagues
(without credentials), created in the app from vendor templates, or imported
from Cisco `.pcf`, vpnc, NetworkManager, `ipsec.conf` and FortiClient. Every
mode is tested end to end, and the engine on seven distributions.

> **For when** your org migrates off FortiGate SSL-VPN to IPsec (or runs
> legacy IKEv1 + XAuth) and FortiClient Linux drops IPsec / locks it behind
> EMS.

<p align="center">
  <img src="docs/screenshots/connected-en-light.png" width="260" alt="Connected: virtual IP, time, traffic, networks and the connection log">
  <img src="docs/screenshots/profiles-en-light.png" width="260" alt="Profiles, each with its security level">
  <img src="docs/screenshots/system-en-dark.png" width="260" alt="System: the network component and the diagnostics, in the dark theme">
</p>

Downloads: [Releases](https://github.com/lucastelso/ikebox/releases)
(AppImage, `.deb`, `.rpm`, signed). What changed: [CHANGELOG](CHANGELOG.md).
Release key ([packaging/keys](packaging/keys/)): `6F3F 99EA 25FA F76F CF98  655C B357 4751 2185 8FC5`.

---

## Why this project exists

Many companies and public agencies still run VPN concentrators (FortiGate,
for example) configured with IKEv1 and old algorithms. On Windows and macOS,
the vendor ships an official client, such as FortiClient. On Linux, support
was dropped, and the native tools do not help:

- current distributions, with their crypto policies, refuse or no longer
  offer those algorithms;
- NetworkManager does not handle the **group PSK + XAuth in aggressive mode**
  combination well.

Since 2025 this reaches many more people. For years, Linux users reached
FortiGate VPNs over SSL-VPN, with openfortivpn or openconnect. FortiOS 7.6.3
(April 2025) [removed SSL-VPN tunnel mode on every FortiGate model](https://docs.fortinet.com/document/fortigate/7.6.3/fortios-release-notes/173430/ssl-vpn-tunnel-mode-no-longer-supported),
and Fortinet's replacement is IPsec dial-up. On Linux, FortiClient's free
VPN-only client [has no IPsec](https://docs.fortinet.com/document/forticlient/7.4.3/administration-guide/269779/standalone-vpn-client);
the full client needs an EMS license, cannot create personal IPsec tunnels,
and in version 8.0 [speaks IKEv2 only](https://docs.fortinet.com/document/forticlient/8.0.0/administration-guide/494391/configuring-an-ipsec-vpn-connection).
Organizations that stay on FortiOS 7.4 keep SSL-VPN for now: its engineering
support ends on [11 May 2027](https://community.fortinet.com/fortigate-3/technical-tip-fortios-end-of-support-change-for-fortios-v7-4-and-v7-6-224876).

Ikebox solves this by shipping **its own strongSwan** (6.1.0, compiled
from the official source code). It keeps the legacy algorithms without
weakening anything in the system. For the user, it is an app with profiles,
safely stored credentials, diagnostics and a tray icon.

## Who it is for

- **Linux users** who need to reach a corporate IPsec VPN that has no
  official Linux client.
- **Teams** that want to hand a ready-made profile to colleagues, with the
  gateway, proposals, routes and DNS. Each person only enters their own
  credentials.
- **Automation:** there is a command line (`ikebox-cli`) with the same
  logic as the app.

### Who it is not for

| Case | Use |
|---|---|
| FortiGate SSL-VPN tunnel mode (FortiOS 7.6.2 and older; 7.6.3 removed it) | [openfortivpn](https://github.com/adrienverge/openfortivpn) |
| L2TP/IPsec, OpenVPN, WireGuard | Out of scope: there are good native clients |
| Windows / macOS | The vendor's official client |

## Installation

Download the file for your distribution from the
[Releases](https://github.com/lucastelso/ikebox/releases) page:

| Your distribution | File | How to install |
|---|---|---|
| Fedora, openSUSE, RHEL 10 (with EPEL) | `.rpm` | `sudo dnf install ./ikebox-*.x86_64.rpm` |
| Ubuntu, Debian, Mint | `.deb` | `sudo apt install ./ikebox_*_amd64.deb` |
| Others | `.AppImage` | `chmod +x` and open it |

Then open **Ikebox** from the applications menu. With the `.rpm` or the
`.deb`, the package also installs the network component (the part that runs
the VPN); with the AppImage, the app asks for the administrator password
**once** to install it.

Every release is signed: check the download with `SHA256SUMS.asc` and the
project key, or with `gh attestation verify`
([how](docs/installation.md#check-the-download)).

The full walkthrough (first use, updating, uninstalling and building the
packages from source) is in the **[installation guide](docs/installation.md)**.

> Got a profile from a colleague? Follow the **[quick start](docs/quick-start.md)**.

## Languages

The app follows the system language: Portuguese on a Portuguese system,
English on any other. You can change it in **System → Appearance →
Language**. The command line speaks English. The user documentation exists in
both languages (Portuguese versions in [docs/pt-BR](docs/pt-BR/)); the
technical documentation is in English.

## How it works

```
┌──────────────────────────────── Linux host ─────────────────────────────────┐
│  Ikebox (app)  or  ikebox-cli                (your user)        │
│     │ profiles: ~/.config/ikebox   credentials: system keyring        │
│     │ "start the engine" (socket + polkit)   │ VICI (socket 0600, yours)    │
│     ▼                                        │                              │
│  ikebox-helper (root, minimal API)     │                              │
│     │ systemd-run, sandboxed                 ▼                              │
│     └──► charon (embedded strongSwan 6.1.0) ── updown → routes + DNS        │
│              │ XFRM SAs and policies (with if_id)                           │
│              ▼                                                              │
│  kernel: ipsc0 interface (XFRM) ═══════ ESP/UDP 4500 ═══════► VPN gateway   │
└─────────────────────────────────────────────────────────────────────────────┘
```

- **Connecting:**
  - the app asks the **network component** (the helper) to start strongSwan;
  - the helper checks who asked (polkit) and starts strongSwan as a temporary,
    isolated systemd service with network permissions only;
  - the app hands the profile and the credentials to strongSwan in memory,
    through the control socket (VICI), and starts the negotiation.
- **Connected:**
  - the virtual IP, the routes and the VPN DNS live on the dedicated `ipsc0`
    interface;
  - your Wi-Fi/Ethernet interface is not touched;
  - other VPNs (WireGuard, Tailscale) are not affected.
- **Disconnecting:** the strongSwan service stops, and the `ipsc0` interface
  goes away along with the routes, the IP and the DNS.

The details are in [docs/architecture.md](docs/architecture.md). The reason
behind each choice is in the [ADRs](docs/adr/README.md).

## Security and privacy

- **Credentials** (PSK, XAuth username and password):
  - never go to disk, environment variables or logs;
  - the network component, which runs as root, **never** receives them: they
    go from the app straight to strongSwan;
  - "remember credentials" uses the system keyring (GNOME Keyring/KWallet);
  - you can change one at any time without typing the others, and choose
    which are asked at every connection instead of stored.
- **FortiToken and other one-time codes: type your password followed by the
  code** (`password123456`), which is Fortinet's own method for IKEv1.
  **With "The password is a one-time code" on in the profile, it is asked at
  every connection and never stored: not on disk, not in the keyring.** Not
  supported yet: a code sent by email or SMS in a second step (a second
  XAuth request). If your gateway does that, please
  [open an issue](https://github.com/lucastelso/ikebox/issues/new/choose)
  with the anonymized log ([ADR-0025](docs/adr/0025-deferred-xauth-otp-l2tp.md)).
- **Network component:**
  - installed once, with the administrator password; the installer checks
    the hashes of every file;
  - receives from the app only validated numbers, the profile name and the
    DNS settings, never paths or commands; the command strongSwan runs as root
    is fixed by root, not by the app (ADR-0019);
  - connecting without a password is only allowed for the user of the active
    local session (polkit); only that user can stop the VPN or read its log.
- **strongSwan:** runs **without root**, as its own user with `NET_ADMIN`
  only, isolated by systemd (read-only system, no access to devices or
  kernel settings), and only listens on UDP ports 500/4500 **while the VPN is
  connected** ([ADR-0028](docs/adr/0028-charon-without-root.md)).
- **Smartcards and tokens:** the key never leaves the device, and neither the
  key nor the PIN reaches strongSwan
  ([ADR-0029](docs/adr/0029-smartcards-and-tokens.md)).
- **Network use:** only the VPN; the optional update notice (off by default)
  asks GitHub once a day which version is the latest.
- **Logs:** "Copy anonymized" replaces the gateway, IPs and domains with
  placeholders before the log leaves the app.
- **Repository:** contains no data from any real VPN. Profiles with your
  organization's data stay in `presets.local/`, which git ignores, or are
  created and imported by the app itself.
- **Known risks:** legacy VPNs use weak cryptography by nature. This and the
  other risks are in [SECURITY.md](SECURITY.md) and in ADRs
  [0014](docs/adr/0014-privileged-helper-polkit.md),
  [0018](docs/adr/0018-component-installed-by-the-app.md) and
  [0019](docs/adr/0019-forced-updown-and-if-id.md).

## Requirements

- Linux x86_64 with kernel ≥ 4.19 and the `xfrm_interface` module (the default
  in current distributions), glibc ≥ 2.35 and WebKitGTK 4.1.
- systemd ≥ 248 and polkit, the default in desktop distributions.
- `systemd-resolved` running, for the VPN DNS. Without it, the tunnel works by
  IP (Debian and openSUSE do not use it by default).
- Tested automatically on Ubuntu 22.04 and 24.04, Debian 12 and 13, Fedora 45,
  openSUSE Tumbleweed and AlmaLinux 10 ([installation guide](docs/installation.md#tested-distributions)).
  RHEL 9 and its rebuilds are not supported.
- An administrator account, only to install the network component once.
- Optional: Secret Service (GNOME Keyring/KWallet), to remember credentials;
  on GNOME, the AppIndicator extension, for the tray icon.

## Command line

`ikebox-cli` does the same as the app, from the terminal. The `.rpm` and
the `.deb` install it, with a manual page (`man ikebox-cli`) and shell
completions; with the AppImage, build it from source (see the
[CLI guide](docs/cli.md)):

```bash
ikebox-cli doctor             # is this computer ready?
ikebox-cli profiles import my-vpn.json
ikebox-cli secrets set my-vpn
ikebox-cli connect my-vpn     # Ctrl+C disconnects
```

A profile is a JSON file without credentials: see
[docs/profiles.md](docs/profiles.md), which includes the mapping from a
`swanctl.conf`. The full CLI guide is in [docs/cli.md](docs/cli.md).

**Without the desktop app** (servers, WSL, minimal setups): the command line
and the network component build on their own, with no Node, WebKitGTK or
Docker ([CLI only](docs/cli.md#cli-only-without-the-desktop-app)). By
default only the user at the computer's own screen may connect; on a server,
an administrator can allow a group with an optional polkit rule
([servers and remote sessions](docs/cli.md#servers-and-remote-sessions)).

## Development

### Prerequisites

End users need none of this. **To build** the app and its packages:

Fedora:

```bash
sudo dnf install -y rustup nodejs webkit2gtk4.1-devel openssl-devel curl wget file \
  libappindicator-gtk3-devel librsvg2-devel libxdo-devel dbus-devel
sudo dnf group install -y c-development
rustup-init -y --component rustfmt,clippy
```

Debian/Ubuntu:

```bash
sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

- Node.js ≥ 22. Some distributions package an older one (Ubuntu and Debian,
  for example); [nvm](https://github.com/nvm-sh/nvm) reads the version CI
  uses from `.nvmrc`.
- For the embedded strongSwan, compiled the first time: Docker (the pinned
  builder that releases use), or a musl toolchain for
  `native-engine/build.sh --host` (see the
  [packaging guide](docs/packaging.md)).

**To contribute** (what `npm run check` and the tests need, on top of the
above):

- cargo-deny (`cargo install --locked cargo-deny`): licenses and security
  advisories of the Rust dependencies; `npm run check` stops without it.
- shellcheck 0.11.0, optional: without it, or with another version,
  `npm run lint:sh` runs the official Docker image of that version.
- Docker, for the end-to-end tests with a local IPsec gateway (`test:*`).

### Commands

```bash
npm install                 # tools, frontend dependencies and git hooks (development only)
npm run dev:app             # opens the desktop app in development mode (with the Docker engine as a fallback)
npm run check               # everything that must be green before a merge
npm run bundle -- --bundles rpm   # builds the installable package (rpm, deb or appimage)
npm run release:build -- vX.Y.Z   # release packages (all three) in an Ubuntu 22.04 container
npm run test:engine         # end-to-end engine test with a local IPsec gateway
npm run test:docker         # Rust core integration with real Docker (engine, VICI, session)
npm run test:cli            # full CLI flow against the test gateway
npm run test:native         # compiled strongSwan (embedded engine) + end-to-end test
npm run test:systemd        # embedded engine with real systemd in a container (sandbox, 2 users, attack)
npm run test:modes          # IPsec modes on the same path: IKEv1 main/aggressive, PSK, XAuth, IKEv2; NAT-T, PFS, VIP, full tunnel
npm run test:packaging      # network component installer, as root in a container
npm run test:compat         # test:systemd repeated on seven distributions (Ubuntu, Debian, Fedora, openSUSE, AlmaLinux)
tests/compat/packages.sh <dir>  # installs built .deb/.rpm on the same seven, with their package managers
scripts/test-native.sh      # installs the real component (sudo) and tests the CLI through it
scripts/check-private.sh    # looks for private data in the staged content
```

The end-to-end tests start a **fake IPsec gateway** in a container and connect
to it with IKEv1 aggressive mode, PSK + XAuth and modp1024/modp768, the same
family as legacy VPNs. They check:

- the interface, the routes, the split DNS and a ping through the tunnel;
- that the logs have no secrets;
- that everything is cleaned up on disconnect, even after the engine is
  killed;
- the full tunnel (`0.0.0.0/0`), in an isolated network namespace;
- that a malicious VICI client cannot choose the command run as root.

No test uses a real VPN.

### Repository layout

```
crates/core/     Rust core: profiles, secrets, engine, session, diagnostics, network component, i18n
crates/cli/      ikebox-cli
crates/proto/    protocol between the app and the helper (shared validation)
crates/helper/   ikebox-helper: the network component that runs as root
src-tauri/       desktop app (Tauri v2): thin commands over the core, DTOs, tray, packages
src/             interface (React 19 + TypeScript + Tailwind 4 + shadcn/ui components), src/i18n
native-engine/   embedded strongSwan build (source verified by SHA-256 + GPG, security patches)
engine/          engine scripts (entrypoint, updown, config) and the test Docker image
packaging/       systemd units, polkit policy and the network component installer
scripts/         utilities (private data, shellcheck, component bundle, release)
tests/           end-to-end tests (engine, CLI, systemd) and the installer test
docs/            guides, architecture, roadmap, development log, ADRs; docs/pt-BR in Portuguese
assets/          logo (icon source)
presets/         generic profile examples (yours go in presets.local/, ignored)
```

### Workflow

- One branch per feature.
- [Conventional Commits](https://www.conventionalcommits.org/) in English
  (the commits before 0.2.0 are in Portuguese).
- `--no-ff` merges into `main` with `npm run check` green.

The details are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Documentation

Using it:

- **[Installation guide](docs/installation.md)** ([pt-BR](docs/pt-BR/instalacao.md))
- **[Quick start: connect with a profile you received](docs/quick-start.md)** ([pt-BR](docs/pt-BR/guia-rapido.md))
- [Connection profiles (format, importing, sharing with colleagues)](docs/profiles.md)
- [Command line (ikebox-cli)](docs/cli.md)
- [Security](SECURITY.md) ([pt-BR](docs/pt-BR/seguranca.md)) · [Support](SUPPORT.md) · [Changelog](CHANGELOG.md)

How it is built:

- [Architecture](docs/architecture.md) and the [architecture decisions (ADRs)](docs/adr/README.md)
- [Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md)
- [How releases are built, signed and published](docs/release.md)

Development records, kept public for transparency: the
[roadmap](docs/roadmap.md), the [development log](docs/development-log.md)
(every step and problem, since the first commit), the
[security audit](docs/audits/v0.2.0.md) and the
[current state](docs/resume.md).

## Built on strongSwan

Ikebox would not exist without [strongSwan](https://www.strongswan.org/), the
open-source IPsec implementation of the strongSwan project and its
contributors. Every key exchange, every SA and every packet that Ikebox
protects goes through strongSwan's charon: Ikebox builds it from the official,
signature-checked release, adds a few small patches that narrow what a local
client may ask of it (all in `native-engine/patches/`, each explained in an
ADR), and wraps it in the sandbox, the interface and the profiles. Security
problems in strongSwan itself go to [the strongSwan project](https://www.strongswan.org/security.html).
Ikebox is an independent project, not affiliated with or endorsed by
strongSwan.

## License

[GPL-3.0-or-later](LICENSE). Any redistributed version must stay open source,
which is what you expect from a security tool. The reason for the choice is in
[ADR-0017](docs/adr/0017-gpl-3-license.md). strongSwan, OpenSSL and musl, embedded
in the engine, and the libraries compiled into the app have their own
licenses: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The installed
app carries every text in `/usr/lib/ikebox/licenses/`, and each release
attaches the source of the embedded engine. The logo (`assets/logo.svg`) was
made for this project and is under the same license.
