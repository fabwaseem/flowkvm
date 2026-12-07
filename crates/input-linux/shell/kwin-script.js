// FlowKVM full-screen helper for KDE Plasma (KWin script, Plasma 5 and 6).
//
// Wayland doesn't let apps see other apps' windows, so FlowKVM can't tell by itself when a game
// or a video is full screen. This script tells it: whenever the active window changes or goes in
// or out of full screen, it calls FlowKVM's SetActive(fullscreen, pid) on the session bus.
// Installed by FlowKVM (Settings → Stay on this PC → Set up); nothing is sent anywhere else.
var watched = null;

function active() {
  return workspace.activeWindow !== undefined ? workspace.activeWindow : workspace.activeClient;
}

function send() {
  var w = active();
  callDBus(
    "dev.flowkvm.Shell",
    "/dev/flowkvm/Shell",
    "dev.flowkvm.Shell1",
    "SetActive",
    !!(w && w.fullScreen),
    w && w.pid > 0 ? w.pid : 0,
  );
}

function watch() {
  if (watched) watched.fullScreenChanged.disconnect(send);
  watched = active();
  if (watched) watched.fullScreenChanged.connect(send);
  send();
}

(workspace.windowActivated || workspace.clientActivated).connect(watch);
watch();
