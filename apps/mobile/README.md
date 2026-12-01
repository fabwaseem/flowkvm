# FlowKVM Remote (phone app)

A touchpad and keyboard for your PCs, as an Android and iPhone app. It connects to a PC's
**phone remote** (FlowKVM → Settings → Phone remote) over the local network and controls
whichever PC has the pointer, including switching between PCs.

It does what the browser page the PC serves does, plus:

- remembers your PCs (address and PIN), so opening the remote is one tap;
- reconnects by itself after Wi-Fi hiccups or a PC restart;
- connects from Rust, so phones' restrictions on unencrypted connections from app pages
  don't get in the way.

Built with [Tauri 2](https://v2.tauri.app/) (Rust + the remote page in `apps/phone-ui/`, the same page the PC serves to phone browsers). It has its
own Cargo workspace and isn't built with the desktop app.

## Build

Requirements: Rust, Node.js, and the Android SDK/NDK (Android) or Xcode (iOS, on a Mac). See
Tauri's [prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
cd apps/mobile
npm install

# Android
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
npm run android:init      # once: creates src-tauri/gen/android
npm run android:dev       # on a connected phone or emulator
npm run android:build     # release APK/AAB

# iOS (on a Mac)
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
npm run ios:init          # once: creates src-tauri/gen/apple
npm run ios:dev
npm run ios:build

# Try it on the computer
npm run dev
```

### After `init`

- **iOS**: add to `src-tauri/gen/apple/flowkvm-remote_iOS/Info.plist`:

  ```xml
  <key>NSLocalNetworkUsageDescription</key>
  <string>FlowKVM Remote connects to your PCs on this network.</string>
  ```

  Without it, iOS blocks connections to the PC.

- **Android**: nothing extra; the connection is made from Rust, which Android's cleartext
  rules for web content don't apply to. The `INTERNET` permission is added by Tauri.

## How it talks to the PC

Same messages as the PC's own page (`apps/desktop/src-tauri/src/phone.rs`):

1. `GET /pair?id=<32 hex>&name=<phone name>` → 204 once the phone is accepted on the PC (at once
   for a phone accepted before), 403 declined, 408 nobody answered within 90 seconds.
2. WebSocket `GET /ws?id=<32 hex>`; the PC sends its status every second
   (`{"pc", "pointer_on", "pcs": [{"id", "name"}]}`) and the app sends input:

| Message | Meaning |
| --- | --- |
| `{"t":"m","x":5,"y":-3}` | move the pointer by (x, y); past a screen edge it goes on to the next PC |
| `{"t":"b","b":1,"d":true}` | button 1 (left), 2 (right) or 3 (middle) down/up |
| `{"t":"w","x":0,"y":-40}` | scroll |
| `{"t":"k","c":"hello"}` | type text |
| `{"t":"s","k":"Enter"}` | a named key (Enter, Backspace, Escape, Tab, arrows, Home, End, PageUp, PageDown, Insert, Delete, PrintScreen, F1–F12) |
| `{"t":"x","c":"ctrl+shift+t"}` | a shortcut; parts are modifiers (ctrl, alt, shift, win), letters, key names or media keys (volumeup, volumedown, mute, playpause, next, prev) |
| `{"t":"z","d":120}` | pinch zoom: Ctrl + scroll (positive zooms in) |
| `{"t":"sw","id":"…"}` | move the pointer to a PC (`""` = the PC the phone is connected to) |
| `{"t":"f"}` | show where the pointer is (the laser pointer) |
| `{"t":"cs","c":"text"}` | put text on the PC's clipboard |
| `{"t":"cg"}` | ask for the PC's clipboard text; the PC answers `{"clip":"…"}` |

Photos and files: `POST /upload?id=<32 hex>&name=<file name>` with the bytes as the body (200 MB
at most); they land in the PC's received files folder. The status also carries `macs`, the
PC's network addresses, which the app keeps to wake that PC later (Wake-on-LAN).

Needs FlowKVM 0.8.2 or later on the PC (for `/pair`); zoom, media keys and edge crossing need 0.9.0; the laser pointer, clipboard, files and wake need 0.9.2.
