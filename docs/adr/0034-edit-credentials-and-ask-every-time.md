# ADR-0034: Editing the stored credentials, and asking for some every time

- **Status:** Accepted. Ikebox 1.2.0.
- **Date:** 2027-01-02

## Context

A VPN password changes, usually because the company makes it expire. Until
1.1.0 the app had no way to replace only that one: it asked for credentials
when one was missing from the keyring, or offered to type **all** of them
again after an error it recognized as a wrong credential. When the error was
not recognized (some gateways just go silent after a wrong password), the
way out was to delete the VPN and register it again, with the group PSK and
everything else.

People also differ in what they want stored. Some keep everything in the
keyring; others want to type the password at every connection, but not a
long group PSK. "Remember" was one checkbox for all the fields, at the moment
of connecting.

## Decision

- **The credentials can be edited at any time**, with a key button next to
  **Connect** and another on each profile. Both open the same dialog, which
  is also where "Enter credentials" goes after an error.
- **What is stored never comes back to the interface.** The dialog says
  "in the keyring" and shows the username masked, as `secrets status` does.
  A blank field keeps what is stored; only what is typed changes.
- **Two ways to save:**
  - **Save and connect** replaces what is stored only once the gateway
    accepts the connection (the rule of audit P2, `connect_then_remember`).
    A mistyped password leaves the old one in place.
  - **Save** replaces it at once, without checking, because the person asked
    for that, as `ikebox-cli secrets set` always did. It is the only one
    available while a VPN is active.
- **"Ask every time", one per field** (PSK, username, password; XAuth and
  EAP). A marked field leaves the keyring at once, and is neither read from
  it nor stored in it, even with "Remember" checked. In the CLI, `secrets
  ask`.
- **The choice stays out of the profile.** It is in
  `~/.config/ikebox/ask-every-time.json` (0600, atomic writes), with the
  profile ids and the names of the fields, never a value. A profile is shared
  with colleagues, and the choice is of one person on one computer; a new
  field there would also need a new schema, which older versions refuse.
- **A file that cannot be read is an error**, not "nothing was chosen":
  otherwise a password the person asked not to keep would be stored. Nothing
  is read or stored until the file is fixed or deleted, and the message says
  where it is.
- **In the code, the choice is an argument** of `Credentials::load`,
  `Credentials::save` and `connect_then_remember`, so a new caller cannot
  forget it.
- One-time codes (`otp`) and the PIN of a token are shown marked and locked:
  the VPN or the token requires them every time. A certificate, which is
  imported and not typed, has no such choice; a new one can be chosen in the
  same dialog.

## Consequences

- Changing an expired password takes one field, in the app or with
  `secrets set`, which already kept the others.
- Deleting a profile also deletes its choices.
- An older version ignores the new file: after a downgrade, a field marked
  "ask every time" is asked, since it is not stored, but "Remember" would
  store it again.
- "Save" can store a wrong password. The next connection fails, says so, and
  offers the same dialog.

## Alternatives considered

- **Showing the stored password, with an eye button:** useful to check a
  typo, but it takes the secret from the keyring to the web view, where it
  never was. Rejected.
- **A field in the profile, as `otp`:** `otp` describes the VPN, the same for
  everyone; this is a preference of the person. Rejected.
- **One "never remember" switch for the whole profile:** simpler, but it
  makes people type the group PSK every day to protect the password.
  Rejected.
- **Testing the credentials without connecting:** IKEv1 has no such thing;
  the test would be a connection, and each wrong attempt may count towards a
  lockout. "Save and connect" is that test.
