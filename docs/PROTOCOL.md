# FlowKVM Wire Protocol

All frames travel inside a TLS 1.3 stream over TCP. Integers are **little-endian**.

Two version numbers are involved:

* the **frame format** (the 24-byte header), version 1, unchanged since 0.1;
* the **session protocol**, negotiated in HELLO: **1** (0.1 to 0.3) carries Windows key codes;
  **2** (0.4+) carries USB HID key codes, lock-key state, scroll flags and peer information, so
  Windows, macOS and Linux can control each other. A 0.4 PC talking to a 0.3 PC uses protocol 1
  and converts keys at the edge; messages marked *(2)* below are never sent on a protocol 1
  session.

## Frame header (24 bytes)

| offset | size | field | notes |
|---|---|---|---|
| 0 | u8 | `version` | Frame format, always `1`. Other values are rejected. |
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
| 0x12 | INPUT_MOUSE_WHEEL *(1)* | H→C | `axis u8 (0 vertical, 1 horizontal), delta i32` |
| 0x13 | INPUT_KEY *(1)* | H→C | `vk u16, scan u16, flags u8 (bit0 up, bit1 extended)` (Windows codes) |
| 0x14 | INPUT_STATE_SNAPSHOT *(1)* | H→C | `scan_bits [64], vk_bits [32], buttons u8` |
| 0x15 | INPUT_KEY_HID *(2)* | H→C | `page u16, usage u16, flags u8 (bit0 up, bit1 repeat)` |
| 0x16 | INPUT_STATE_SNAPSHOT_HID *(2)* | H→C | `keys [72] (bit per key slot), buttons u8` |
| 0x17 | INPUT_MOUSE_WHEEL_EX *(2)* | H→C | `axis u8, delta i32, flags u8 (bit0 continuous)` |
| 0x18 | LOCK_STATE *(2)* | H→C | `bits u8 (1 Caps, 2 Num, 4 Scroll)`: the client toggles its lock keys to match |
| 0x20 | HEARTBEAT | H→C | `t_us u64` (sender monotonic clock) |
| 0x21 | HEARTBEAT_ACK | C→H | `t_us u64 (echo), stats ClientStats` |
| 0x22 | PEER_INFO *(2)* | both, once after AUTHENTICATE | `os u8 (0 unknown, 1 Windows, 2 macOS, 3 Linux), caps u32, detail str16` |
| 0x23 | SWAP_ROLES *(2)* | both | empty. The receiver takes the other role (host ↔ client) and the two reconnect; sent only to peers whose PEER_INFO has caps bit `32` |
| 0x30 | SCREEN_TOPOLOGY | C→H (H→C informational) | `count u8, count × Monitor` |
| 0x24 | DEVICE_STATUS *(2)* | both | `battery u8 (0-100, 255 = none), charging u8, wifi u8 (0-100, 255 = unknown), idle_s u16 (seconds since input, 65535 = unknown), count u8 (≤ 8), count × mac [6]`. Sent after PEER_INFO and when it changes (at most every 15 s); only to peers with caps bit `64` |
| 0x25 | LOCK_SCREEN *(2)* | both | empty. The sender's screen was locked; the receiver locks too when "Lock together" is on. Only to peers with caps bit `128` |
| 0x26 | GAMEPAD *(2)* | H→C | `index u8 (0-3), buttons u16 (XInput bits), left_trigger u8, right_trigger u8, lx i16, ly i16, rx i16, ry i16, reserved u16`. Only to peers with caps bit `512` |
| 0x27 | ARRANGEMENT *(2)* | H→C | `count u8, count × Monitor` (the host's screens), `count u8, count × (x i32, y i32, w i32, h i32)` (each of the client's screens in the host's arrangement). Two-way control: only to peers with caps bit `1024` |
| 0x28 | KEEP_AWAKE *(2)* | both | empty. Someone is using the sender (sent at once after a break, then every 20 s): the receiver turns its screen on and resets its sleep timers. Only to peers with caps bit `2048` |
| 0x29 | SETTING_SYNC *(2)* | both | `name str16 (≤ 64), on u8`. An option that only works when connected PCs agree is set on the host (`two_way`, `audio_follows_pointer`, `lock_together`, `keep_awake_together`, `rich_text`). H→C, sent for every option after the client's PEER_INFO and whenever one changes; the client follows the host's value. Only to peers with caps bit `4096` |
| 0x2A | POINTER_HERE *(2)* | H→C | `here u8`. Sent when the pointer arrives on this client (1) or leaves it (0), and once after PEER_INFO; used to dim the screens without the pointer. Only to peers with caps bit `8192` |
| 0x2B | FIND_POINTER *(2)* | H→C | Empty. Ctrl was tapped on its own or the mouse shaken on the host while the pointer is on this client: show where the pointer is. Only to peers with caps bit `16384` |
| 0x2C | POWER *(2)* | both | `action u8`: 1 sleep, 2 restart, 3 shut down, 4 screen off. "Power actions for all PCs": the receiver does it unless it turned that off; a host passes a client's request on to its other clients. Only to peers with caps bit `32768`; 4 ("Screens off together": the PC in use started its screen saver or turned its screen off) only to peers with caps bit `65536`, and a receiver someone used in the last 30 s keeps its screen on |
| 0x2D | NOTIFY *(2)* | both | `from str16 (≤256)`, `app str16 (≤64)`, `title str16 (≤256)`, `body str16 (≤1024)`: a notification shown on `from` (a PC, or a phone connected to it). The receiver shows it if the pointer is on it; a host passes a client's on to its other clients. Only to peers with caps bit `131072` |
| 0x31 | CLIPBOARD_UPDATE | both | `format u8, data bytes32`. Format `1`: UTF-8 text. Format `2` (only to peers with caps bit `256`): `text_len u32, text, html` (UTF-8, HTML fragment) |
| 0x40 | RELEASE_ALL | H→C | empty |
| 0x41 | DISCONNECT | both | `reason u8` |
| 0x42 | ERROR | both | `code u16, message str16` |
| 0x50 | CLIP_OFFER | both, transfer link only | `id u64, kind u8 (1 image, 2 files), total u64, text bytes32, count u32, count × (dir u8, size u64, path str16 ≤ 1024)` |
| 0x51 | CLIP_CHUNK | both, transfer link only | `id u64, data bytes32 (≤ 256 KiB)` |
| 0x52 | CLIP_DONE | both, transfer link only | `id u64` |
| 0x53 | CLIP_CANCEL | both, transfer link only | `id u64, reason u8 (1 superseded, 2 refused, 3 failed)` |
| 0x54 | CLIP_ANNOUNCE *(0.6+)* | both, transfer link only | same as CLIP_OFFER; no data follows. Files are available on request |
| 0x55 | CLIP_FETCH *(0.6+)* | receiver → sender | `id u64, index u32`: send entry `index`, or everything as CLIP_OFFER/CHUNK/DONE when `index` = 0xFFFFFFFF |
| 0x56 | CLIP_PART *(0.6+)* | sender → receiver | `id u64, index u32, data bytes32`: data of the fetched entry |
| 0x57 | CLIP_PART_END *(0.6+)* | sender → receiver | `id u64, index u32`: the fetched entry is complete |
| 0x54 | CLIP_ANNOUNCE *(0.6+)* | both, transfer link only | same as CLIP_OFFER; no data follows. Files are available on request |
| 0x55 | CLIP_FETCH *(0.6+)* | receiver → sender | `id u64, index u32`: send entry `index`, or everything as CLIP_OFFER/CHUNK/DONE when `index` = 0xFFFFFFFF |
| 0x56 | CLIP_PART *(0.6+)* | sender → receiver | `id u64, index u32, data bytes32`: data of the fetched entry |
| 0x57 | CLIP_PART_END *(0.6+)* | sender → receiver | `id u64, index u32`: the fetched entry is complete |

Encodings: `str16` = u16 length + UTF-8 (max 256 bytes for names); `bytes16` = u16 length + bytes;
`bytes32` = u32 length + bytes.

`Monitor` = `id str16, x i32, y i32, width u32, height u32, dpi u16, primary u8`.

`ClientStats` = `injected u64, rejected_dup u64, rejected_session u64, inject_p50_us u32,
inject_p95_us u32, inject_p99_us u32, held_keys u16, held_buttons u8`.

### Keys (protocol 2)

A key is the **physical key**, as a USB HID usage: page `0x07` (keyboard), `0x0C` (consumer: media
and browser keys), `0x01` (system sleep/wake) or the vendor page `0xFF00`, which carries a Windows
virtual-key code for the rare key with no HID equivalent (only Windows receivers type those). The
receiver's own keyboard layout turns the key into a character, exactly like a keyboard plugged into
it. Conversion tables live in `crates/protocol/src/keys.rs`.

Every supported key has a **slot** (0..576) for bitsets: keyboard-page usages 4..255 use their
usage, a fixed list of consumer/desktop keys uses 256..319, vendor-page VKs use 320 + VK. Keys
without a slot are rejected by the decoder.

`repeat` marks an auto-repeat of a key that is already down, so receivers that don't repeat
injected keys themselves (macOS) can mark the event as a repeat. Windows' fake Left Ctrl before
AltGr is never sent: every receiver produces AltGr from Right Alt.

When exactly one side is a Mac, the host swaps Ctrl and Cmd/Windows on keys and snapshots it sends
(setting `input.ctrl_cmd_swap`: `auto`, `always`, `never`).

`caps` in PEER_INFO: `1` can capture (control others), `2` can inject (be controlled), `4` text
clipboard, `8` pictures and files, `16` lock-key sync, `32` understands SWAP_ROLES, `64` sends and understands DEVICE_STATUS, `128` understands
LOCK_SCREEN, `256` understands formatted clipboard text (CLIPBOARD_UPDATE format 2), `512` can play game
controller input, `1024` two-way control (the client also sends its own input to the host, as
input messages on the same session), `2048` understands KEEP_AWAKE, `4096` understands
SETTING_SYNC, `8192` understands POINTER_HERE, `16384` understands FIND_POINTER, `32768` understands POWER, `65536` understands POWER action 4 (screen off), `131072` understands NOTIFY. A PEER_INFO may be sent again later when capabilities change (a controller
driver was installed). `detail` explains a missing capability for
display on the other PC (for example a macOS permission that is off).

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

* `version` in the header is the frame format; `HELLO` advertises the supported session protocol
  range; both sides use `min(max_h, max_c)` and fail if below `max(min_h, min_c)`.
* A message added in a later session protocol is only sent on sessions that negotiated it, so
  older peers never see it. Protocol 1 HELLO, key and snapshot encodings are byte-identical to 0.3.
* Golden byte vectors for every message live in `crates/protocol/tests/compat.rs`; changing an
  encoding requires a new message type or a new session protocol version.

## Transfer connection additions (0.7)

| Type | Name | Payload |
|---|---|---|
| 0x58 | AUDIO | `rate u32, channels u8, pcm bytes32` (interleaved 16-bit little-endian samples, at most 16 KiB). Sent only to peers reporting version 0.7 or later; played only while that peer has the pointer |
| 0x59 | MIC_CONTROL | `on u8`. "Send me your microphone" (1) or stop (0). Sent only to peers reporting version 0.9.3 or later |
| 0x5A | MIC_AUDIO | `rate u32, channels u8, pcm bytes32`, like AUDIO: the sender's microphone, sent while the peer asked for it and played into its virtual audio cable |
| 0x5B | CAM_CONTROL | `on u8`. "Send me your camera" (1) or stop (0). Sent only to peers reporting version 0.9.3 or later |
| 0x5C | CAM_FRAME | `width u16, height u16, jpeg bytes32` (at most 1 MiB): one frame of the sender's camera, sent while the peer asked for it and shown in its virtual camera |
