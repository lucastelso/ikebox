# ADR-0035: No code in the engine that the GPL cannot carry (single DES from OpenSSL)

- **Status:** Accepted. Ikebox 1.2.0. Amends ADR-0017 and ADR-0027.
- **Date:** 2027-01-02

## Context

The maintainer asked for a review of the licenses of the strongSwan in the
packages before 1.2.0. The engine is one static executable: every file
compiled into it is distributed under the GPL version 3, which strongSwan's
"version 2 or later" allows and OpenSSL's Apache-2.0 requires (ADR-0017,
ADR-0027).

One file did not fit: `des_crypter.c`, the whole of strongSwan's **`des`
plugin**. It is Eric Young's DES library under its original SSLeay license,
which has an advertising clause and says that the code "cannot simply be
copied and put under another distribution licence [including the GNU Public
Licence.]". The FSF lists that license as incompatible with the GPL.
strongSwan's own license names the plugin as an exception to its terms, and
its permission to combine with "code included in the standard release of the
OpenSSL project's OpenSSL library" may or may not reach a copy that came from
elsewhere. strongSwan does not build the plugin by default, and neither
Debian, Alpine nor Fedora ships it. Ikebox did, from 1.0.0 to 1.1.0, and
without the notice that the license asks for.

Ikebox needs the cipher: DES-ECB is part of EAP-MSCHAPv2 (ADR-0023), and some
old IKEv1 gateways still only do single DES.

## Decision

- **The `des` plugin is out of the engine.** Nothing else of strongSwan that
  the engine compiles has such terms.
- **Single DES comes from OpenSSL**, which has the same cipher under
  Apache-2.0. EVP reaches it only through the legacy provider, a module that
  a static build cannot load (ADR-0027), but the low-level functions of
  libcrypto (`DES_ncbc_encrypt`, `DES_ecb_encrypt`) need no provider. Patch
  `0005` adds them to strongSwan's `openssl` plugin, for DES-CBC and
  DES-ECB. 3DES, which the `des` plugin provided first, now comes from the
  `openssl` plugin, as it already could.
- **MD4 and MD5 stay** in strongSwan's own plugins. Their files are
  GPL-2.0-or-later and only ask for a phrase about RSA Data Security, which
  the license texts of the engine carry.
- **The build enforces it.** `build-strongswan.sh` reads which source files
  were compiled (automake's dependency lists) and stops if one of them has an
  advertising clause or refuses other licenses. From the same list it writes
  `share/licenses/strongswan/NOTICES.txt`, with the MIT, BSD and RSA notices
  that must go with the binary. `verify-release.sh` refuses a package without
  that file, or whose engine was configured with the `des` plugin.
- Ikebox's patches to strongSwan are under the project's license,
  GPL-3.0-or-later. They do not extend strongSwan's OpenSSL exception, which
  the engine no longer needs: Apache-2.0 is compatible with version 3.

## Consequences

- The license of Ikebox does not change: the problem was what went into the
  engine, not the terms of the project.
- The same algorithms as before, checked with strongSwan's own test vectors:
  a build of the old and one of the new engine with the `test-vectors` plugin
  list the same algorithms and pass the same tests. `test:modes` now
  connects with 3DES and with DES in phase 1, next to EAP-MSCHAPv2.
- OpenSSL marks these functions as deprecated. They exist in all of 3.x and
  are checked at every build, which would fail without them; a future major
  version without them would mean dropping single DES and, with it,
  EAP-MSCHAPv2, or another implementation under a compatible license.
- One more patch to port when strongSwan changes.

## Alternatives considered

- **Keep the plugin and reproduce its notice**, relying on strongSwan's
  exception: arguable terms in every package, for a cipher OpenSSL already
  has.
- **Drop single DES:** it would break EAP-MSCHAPv2, which is how IKEv2
  logs in with a username and a password.
- **Another license for Ikebox:** the conflict is with strongSwan's GPL, not
  with the project's.
