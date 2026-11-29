# FlowKVM Wire Protocol (version 1)

All frames travel inside a TLS 1.3 stream over TCP. Integers are **little-endian**.

## Frame header (24 bytes)

| offset | size | field | notes |
|---|---|---|---|
| 0 | u8 | `version` | `1`. Unknown versions are rejected with `ERROR(UnsupportedVersion)`. |
| 1 | u8 | `type` | see table below |
| 2 | u16 | `flags` | reserved, must be 0 in v1 |
| 4 | u32 | `payload_len` | ≤ per-type limit and ≤ global `MAX_PAYLOAD` (1 MiB) |
| 8 | u64 | `session_id` | 0 during handshake; random non-zero id after `AUTHENTICATE` |
| 16 | u64 | `seq` | strictly increasing per sender per session, starting at 1 |
| 24 | … | payload | |

A receiver validates the header **before** reading the payload; oversized frames close the
connection without allocating.

## Message types

| id | name | direction | payload |
|---|---|---|---|
| 0x01 | HELLO | both | `min_ver u8, max_ver u8, role u8 (0 host,1 client), machine_id [16], nonce [32], name str16, app_version str16 [, purpose u8]` |
| 0x02 | PAIR_REQUEST | C→H | `spake_msg bytes16, name str16` |
| 0x03 | PAIR_RESPONSE | both | `stage u8 (1 host-reply, 2 client-confirm), spake_msg bytes16, confirm [32]` |
| 0x04 | AUTHENTICATE | both | `session_id u64 (0 from client; new id from host), mac [32]` |
| 0x10 | INPUT_MOUSE_MOVE | H→C | `mode u8 (0 abs, 1 rel), x i32, y i32` (9 bytes) |
| 0x11 | INPUT_MOUSE_BUTTON | H→C | `button u8 (1 L,2 R,3 M,4 X1,5 X2), down u8` |
| 0x12 | INPUT_MOUSE_WHEEL | H→C | `axis u8 (0 vertical, 1 horizontal), delta i32` |
| 0x13 | INPUT_KEY | H→C | `vk u16, scan u16, flags u8 (bit0 up, bit1 extended)` |
| 0x14 | INPUT_STATE_SNAPSHOT | H→C | `scan_bits [64], vk_bits [32], buttons u8` |
| 0x20 | HEARTBEAT | H→C | `t_us u64` (sender monotonic clock) |
| 0x21 | HEARTBEAT_ACK | C→H | `t_us u64 (echo), stats ClientStats` |
| 0x30 | SCREEN_TOPOLOGY | C→H (H→C informational) | `count u8, count × Monitor` |
| 0x31 | CLIPBOARD_UPDATE | both | `format u8 (1 = UTF-8 text), data bytes32` |
| 0x40 | RELEASE_ALL | H→C | empty |
| 0x41 | DISCONNECT | both | `reason u8` |
| 0x42 | ERROR | both | `code u16, message str16` |
| 0x50 | CLIP_OFFER | both, transfer link only | `id u64, kind u8 (1 image, 2 files), total u64, text bytes32, count u32, count × (dir u8, size u64, path str16 ≤ 1024)` |
| 0x51 | CLIP_CHUNK | both, transfer link only | `id u64, data bytes32 (≤ 256 KiB)` |
| 0x52 | CLIP_DONE | both, transfer link only | `id u64` |
| 0x53 | CLIP_CANCEL | both, transfer link only | `id u64, reason u8 (1 superseded, 2 refused, 3 failed)` |

Encodings: `str16` = u16 length + UTF-8 (max 256 bytes for names); `bytes16` = u16 length + bytes;
`bytes32` = u32 length + bytes.

`Monitor` = `id str16, x i32, y i32, width u32, height u32, dpi u16, primary u8`.

`ClientStats` = `injected u64, rejected_dup u64, rejected_session u64, inject_p50_us u32,
inject_p95_us u32, inject_p99_us u32, held_keys u16, held_buttons u8`.

## Handshake

```
client                                   host
  ── TLS 1.3 ClientHello (client cert) ──►
  ◄─ TLS 1.3 (host cert) ────────────────
  ── HELLO(nonce_c) ─────────────────────►
  ◄─ HELLO(nonce_h) ──────────────────────
  optional pairing (the client user typed the code shown on the host):
  ── PAIR_REQUEST(spake_a, name) ────────►
  ◄─ PAIR_RESPONSE(1, spake_b, confirm_h)    confirm_h = HMAC(Kspake, "flowkvm-pair-confirm|host"   ‖ fp_h ‖ fp_c)
  ── PAIR_RESPONSE(2, -, confirm_c) ─────►   confirm_c = HMAC(Kspake, "flowkvm-pair-confirm|client" ‖ fp_h ‖ fp_c)
     both store K = HKDF-SHA256(Kspake, "flowkvm-pair-key-v1"), peer fingerprint, machine id, name
  authentication (always; the client speaks first so it can choose to pair beforehand):
  ── AUTHENTICATE(0, mac_c) ─────────────►   mac_c = HMAC(K, "flowkvm-auth-v1|client" ‖ nonce_h ‖ nonce_c ‖ fp_h ‖ fp_c ‖ 0)
  ◄─ AUTHENTICATE(S, mac_h) ──────────────   mac_h = HMAC(K, "flowkvm-auth-v1|host"   ‖ nonce_h ‖ nonce_c ‖ fp_h ‖ fp_c ‖ S)
  ◄═ session S frames ════════════════════
```

The host answers an AUTHENTICATE from an unknown fingerprint (or a known fingerprint presenting a
different machine id) with `ERROR(NOT_PAIRED)`. A PAIR_REQUEST while the host is not in pairing mode
gets `ERROR(PAIRING_NOT_ACTIVE)`. Both MACs bind the per-connection nonces, so neither can be
replayed on another connection; the host MAC additionally binds the session id `S`.

Fingerprints are SHA-256 of each side's DER certificate **as observed through TLS**, so a MITM that
terminates TLS on both sides produces mismatching confirmations and gets exactly one online guess per
pairing code (the code is invalidated after any failed attempt and expires after 120 s).

## Sequencing and sessions

* `seq` starts at 1 per session and increases by 1 per frame from that sender.
* Receiver rejects `seq ≤ last_seq` (duplicate / replay) and counts it.
* A gap (`seq > last+1`) is accepted but counted — TCP should never produce one; it indicates a bug.
* Frames whose `session_id` ≠ current session are discarded. Handshake frames use session 0 and are
  invalid after authentication.
* `session_id` is random 64-bit, generated by the host per authenticated connection and bound into
  the host's MAC; frames of an older session are discarded by id, so they cannot affect a new one.

## Transfer link (pictures and files, 0.3+)

Pictures and files never travel on the input session. A client whose host reports
`app_version` ≥ 0.3.0 opens a **second** TLS connection to the same port and sends HELLO with a
trailing `purpose = 1` byte, then authenticates exactly like the input session (no pairing). The
host routes such a connection to its transfer handler; it never becomes an input session and never
replaces one. Older hosts never receive the purpose byte (an input-session HELLO is byte-identical
to 0.2), so mixed versions keep working with text only.

On the link, either side may send `CLIP_OFFER` (entries in order; folders listed before their
contents; for `kind = image` exactly one entry `image.png`), the data of every non-folder entry as
`CLIP_CHUNK`s in order, then `CLIP_DONE`. A newer clipboard change makes the sender stop with
`CLIP_CANCEL(superseded)`; a receiver that does not accept the kind or size answers
`CLIP_CANCEL(refused)`. Receivers validate every path (relative, `/`-separated, no `.`/`..`, no
`\ : * ? " < > |` or control characters, no Windows device names, no trailing dot/space), require
the sizes to add up to `total`, write into a private folder, and set their clipboard only after
`CLIP_DONE` with every byte accounted for.

## Limits

| item | limit |
|---|---|
| any payload | 1 MiB (`MAX_PAYLOAD`) |
| clipboard text | configurable, default 256 KiB, hard max 1 MiB − 16 |
| picture / files per copy | configurable, default 1 GiB (`max_transfer_mb`), checked by sender and receiver |
| entries per CLIP_OFFER | 20 000 (and the offer must fit in 1 MiB) |
| relative path | 1024 bytes |
| monitors per topology | 32 |
| names | 256 bytes |

## Compatibility rules

* `version` in the header is the frame format; `HELLO` advertises the supported range; both sides use
  `min(max_h, max_c)` and fail if below `max(min_h, min_c)`.
* New message types must be ignorable: receivers in v1 reply `ERROR(UnknownType)` only during the
  handshake and silently count unknown types afterwards.
* Golden byte vectors for every message live in `crates/protocol/tests/compat.rs`; changing an
  encoding requires bumping the version.
