// FlowKVM full-screen helper for GNOME Shell (45 and later).
//
// Wayland doesn't let apps see other apps' windows, so FlowKVM can't tell by itself when a game
// or a video is full screen. This extension tells it: whenever the focused window changes or goes
// in or out of full screen, it calls FlowKVM's SetActive(fullscreen, pid) on the session bus.
// Installed by FlowKVM (Settings → Stay on this PC → Set up); nothing is sent anywhere else.
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

export default class FlowKvmExtension extends Extension {
  enable() {
    this._win = null;
    this._winId = 0;
    this._focusId = global.display.connect("notify::focus-window", () => this._watch());
    this._fsId = global.display.connect("in-fullscreen-changed", () => this._send());
    this._watch();
    // FlowKVM may start after a window went full screen: repeat now and then.
    this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_LOW, 5, () => {
      this._send();
      return GLib.SOURCE_CONTINUE;
    });
  }

  disable() {
    global.display.disconnect(this._focusId);
    global.display.disconnect(this._fsId);
    if (this._win && this._winId) this._win.disconnect(this._winId);
    this._win = null;
    if (this._timer) GLib.source_remove(this._timer);
    this._timer = 0;
  }

  _watch() {
    if (this._win && this._winId) this._win.disconnect(this._winId);
    this._win = global.display.focus_window;
    this._winId = this._win ? this._win.connect("notify::fullscreen", () => this._send()) : 0;
    this._send();
  }

  _send() {
    const w = global.display.focus_window;
    const fullscreen = !!w && w.is_fullscreen();
    const pid = w ? Math.max(0, w.get_pid()) : 0;
    Gio.DBus.session.call(
      "dev.flowkvm.Shell",
      "/dev/flowkvm/Shell",
      "dev.flowkvm.Shell1",
      "SetActive",
      new GLib.Variant("(bu)", [fullscreen, pid]),
      null,
      Gio.DBusCallFlags.NO_AUTO_START,
      1000,
      null,
      () => {}, // FlowKVM not running: nothing to do
    );
  }
}
