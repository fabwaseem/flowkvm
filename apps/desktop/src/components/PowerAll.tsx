// "All PCs: Sleep / Restart / Shut down", from the tray or the Devices page, always confirmed.
import { MoonIcon, PowerIcon, RefreshIcon } from "@hugeicons/core-free-icons";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Button, Dialog, Ico, Menu, MenuItem } from "@/components/ui/fluent";
import { api, errorText, type PowerAction } from "@/lib/api";
import type { Push } from "@/lib/hooks";

const WORDS: Record<PowerAction, { title: string; verb: string; body: string }> = {
  sleep: { title: "Sleep all PCs?", verb: "Sleep", body: "Every connected PC goes to sleep, then this one." },
  restart: { title: "Restart all PCs?", verb: "Restart", body: "Every connected PC restarts, then this one. Unsaved work is lost." },
  shut_down: { title: "Shut down all PCs?", verb: "Shut down", body: "Every connected PC shuts down, then this one. Unsaved work is lost." },
};

/** Ask from anywhere in the window (the Devices menu) to show the confirmation. */
export function askPowerAll(action: PowerAction) {
  window.dispatchEvent(new CustomEvent<PowerAction>("flowkvm-power", { detail: action }));
}

/** The confirmation, mounted once in the app. The tray's "All PCs" items open it too. */
export function PowerAllConfirm({ push }: { push: Push }) {
  const [action, setAction] = useState<PowerAction | null>(null);
  useEffect(() => {
    const fromTray = listen<PowerAction>("power-confirm", (e) => setAction(e.payload));
    const fromWindow = (e: Event) => setAction((e as CustomEvent<PowerAction>).detail);
    window.addEventListener("flowkvm-power", fromWindow);
    return () => {
      fromTray.then((f) => f());
      window.removeEventListener("flowkvm-power", fromWindow);
    };
  }, []);
  const w = action ? WORDS[action] : null;
  const go = () => {
    if (!action) return;
    api.powerAll(action).catch((e) => push("error", errorText(e)));
    setAction(null);
  };
  return (
    <Dialog
      open={!!action}
      onOpenChange={(o) => !o && setAction(null)}
      title={w?.title}
      footer={
        <>
          <Button variant="accent" onClick={go}>
            {w?.verb}
          </Button>
          <Button onClick={() => setAction(null)}>Cancel</Button>
        </>
      }
    >
      <p className="text-body">{w?.body}</p>
      <p className="mt-2 text-caption text-fg-2">PCs where "Sleep and shut down with the other PCs" is off stay on.</p>
    </Dialog>
  );
}

/** The "All PCs" menu on the Devices page. */
export function PowerAllMenu() {
  return (
    <Menu
      trigger={
        <Button size="compact" variant="subtle">
          <Ico icon={PowerIcon} size={14} /> All PCs
        </Button>
      }
    >
      <MenuItem icon={MoonIcon} onSelect={() => askPowerAll("sleep")}>
        Sleep…
      </MenuItem>
      <MenuItem icon={RefreshIcon} onSelect={() => askPowerAll("restart")}>
        Restart…
      </MenuItem>
      <MenuItem icon={PowerIcon} onSelect={() => askPowerAll("shut_down")} danger>
        Shut down…
      </MenuItem>
    </Menu>
  );
}
