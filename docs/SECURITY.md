# FlowKVM Security

FlowKVM injects keyboard and mouse input. Anyone who can talk to the injector can type on your
laptop, so the design goal is: **only an explicitly paired host can ever cause injection.**

## Threat model

In scope: other devices on the same LAN (curious or malicious), passive sniffing, active
man-in-the-middle during and after pairing, replay of captured traffic, malformed/oversized frames,
stolen config folders.

Out of scope: an attacker already running code as your user on either PC (they can inject input
without FlowKVM), physical access, and Windows' own secure desktop (UAC, Ctrl+Alt+Del, lock
screen — FlowKVM does not and will not bypass it).

## Design

| control | implementation |
|---|---|
| No inbound injection endpoint | The **client connects out** to the host. The laptop listens only for UDP discovery beacons, which carry no input and are only hints. |
| Transport encryption | rustls, **TLS 1.3 only**, mutual authentication. TLS 1.2 is disabled in both configs and refused by the verifiers. |
| Device identity | Per-install self-signed ECDSA P-256 certificate (rcgen). Identity = SHA-256 fingerprint of the DER cert as seen inside TLS. |
| Pairing | One-time 8-character code (40 bits, Crockford base32) shown on the host, valid 120 s, **consumed by the first attempt** (right or wrong). Key agreement is **SPAKE2** (Ed25519 group), so a sniffer learns nothing usable and a MITM gets one online guess. Key confirmation binds both TLS fingerprints, so a MITM that terminates TLS on both sides fails confirmation even if it guessed the code. |
| Authentication | Every connection: HMAC-SHA256 with the 256-bit pairing key over both 32-byte nonces, both fingerprints and the session id. Constant-time verification. Unpaired fingerprints, or a known fingerprint presenting another machine id, are rejected. |
| Replay | Fresh random nonces per connection; a random 64-bit session id per session; strictly increasing sequence numbers; frames from other sessions are discarded; a new session starts with release-all. |
| Input validation | Header validated before any payload allocation; per-type exact or maximum lengths; global 1 MiB cap; enum, flag and UTF-8 validation; trailing bytes rejected. 300 k-input mutation fuzzing (`flowkvm-protocol-test fuzz`) runs without panics. |
| Secrets at rest | Private key and pairing keys are wrapped with Windows **DPAPI** (current user). A copied `%APPDATA%\FlowKVM` folder is useless to another user or machine. |
| Logging | Pairing codes after creation, keys and MACs are never logged; `Debug` impls of secret-bearing types redact them. |
| Visibility & kill switch | Connection state in the window and tray; **Emergency release** (hotkey, button, tray) immediately restores local control and releases every remote key; **Disconnect** and **Unpair** in the UI. |

## Known limitations

* The pairing code is short by design (typed by a human). Its security relies on SPAKE2 + one
  attempt per code + 120 s expiry, not on its length.
* Discovery beacons are unauthenticated: an attacker can spoof one to make a client *try* to
  connect somewhere. The TLS fingerprint pin makes that connection fail authentication; the worst
  case is a denial of service, which manual host address entry avoids.
* A non-elevated FlowKVM cannot inject into elevated windows (Windows UIPI). Running elevated is
  the user's choice; FlowKVM never attempts to bypass UIPI or the secure desktop.
* No rate limiting of TLS handshakes from unpaired peers yet (they cannot get past AUTHENTICATE).

## Reporting

Open a private security advisory in the repository rather than a public issue.
