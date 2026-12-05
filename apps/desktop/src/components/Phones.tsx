// Phones under Devices: each phone allowed to connect (FlowKVM Remote or a phone's browser),
// whether it is connected, and what can be done with it.
import { Delete02Icon, SentIcon, SmartPhone01Icon } from "@hugeicons/core-free-icons";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { Button, Dot, Ico, SectionTitle, Stack } from "@/components/ui/fluent";
import { api, errorText, type PhoneDevice } from "@/lib/api";
import type { Push } from "@/lib/hooks";

export function Phones({ push }: { push: Push }) {
  const [phones, setPhones] = useState<PhoneDevice[]>([]);
  const load = useCallback(() => {
    api.phoneDevices().then(setPhones).catch(() => {});
  }, []);
  useEffect(() => {
    load();
    const un = listen("phones-changed", load);
    const t = setInterval(load, 5000);
    return () => {
      un.then((f) => f());
      clearInterval(t);
    };
  }, [load]);
  if (!phones.length) return null;
  return (
    <>
      <SectionTitle>Phones</SectionTitle>
      <Stack>
        {phones.map((p) => (
          <div key={p.id} className="surface-card flex items-center gap-3 px-4 py-3">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-control)] bg-accent-soft text-accent-text">
              <Ico icon={SmartPhone01Icon} size={18} />
            </span>
            <div className="min-w-0 flex-1">
              <div className="truncate text-body-strong">{p.name}</div>
              <div className="flex items-center gap-1.5 text-caption text-fg-2">
                <Dot tone={p.connected ? "success" : "neutral"} />
                {p.connected ? "Connected" : "Not connected: open FlowKVM Remote on it"}
              </div>
            </div>
            <Button
              size="compact"
              disabled={!p.connected}
              onClick={() =>
                api
                  .sendFilesToPhone(p.id)
                  .then((n) => n && push("success", `Sending ${n} file${n === 1 ? "" : "s"} to ${p.name}`))
                  .catch((e) => push("error", errorText(e)))
              }
            >
              <Ico icon={SentIcon} size={14} /> Send files…
            </Button>
            <Button
              size="compact"
              variant="subtle"
              aria-label={`Forget ${p.name}`}
              onClick={() =>
                api
                  .phoneForget(p.id)
                  .then(load)
                  .catch(() => {})
              }
            >
              <Ico icon={Delete02Icon} size={14} />
            </Button>
          </div>
        ))}
      </Stack>
    </>
  );
}
