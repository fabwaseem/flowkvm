import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText, type Config, type EngineEvent, type StatusSnapshot } from "./api";

/** Poll a command while the window is visible. */
export function usePoll<T>(fn: () => Promise<T>, intervalMs: number) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const fnRef = useRef(fn);
  fnRef.current = fn;
  const refresh = useCallback(async () => {
    try {
      setData(await fnRef.current());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => {
    refresh();
    const id = window.setInterval(() => {
      if (document.visibilityState === "visible") refresh();
    }, intervalMs);
    return () => window.clearInterval(id);
  }, [refresh, intervalMs]);
  return { data, error, refresh };
}

export interface Toast {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
}
export type Push = (kind: Toast["kind"], text: string) => void;

/** Subscribe to engine events for the lifetime of a component. */
export function useEngineEvent(cb: (e: EngineEvent) => void) {
  const ref = useRef(cb);
  ref.current = cb;
  useEffect(() => {
    const un = listen<EngineEvent>("engine-event", (e) => ref.current(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);
}

/** Engine status (1 s poll + immediate refresh on engine events) and toast notifications. */
export function useEngine() {
  const status = usePoll<StatusSnapshot>(api.status, 1000);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(1);
  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const push = useCallback<Push>(
    (kind, text) => {
      const id = nextId.current++;
      setToasts((t) => [...t.filter((x) => x.text !== text).slice(-2), { id, kind, text }]);
      window.setTimeout(() => dismiss(id), kind === "error" ? 8000 : 4500);
    },
    [dismiss],
  );
  useEngineEvent((ev) => {
    status.refresh();
    if (ev.type === "notice") push("info", ev.message);
  });
  return { status: status.data, refresh: status.refresh, toasts, push, dismiss };
}

/**
 * Settings that apply as soon as they change (Windows convention: no Save button).
 * Updates are optimistic; a rejected change is rolled back with an error toast.
 */
export function useConfig(push: Push, onSaved?: () => void) {
  const [cfg, setCfg] = useState<Config | null>(null);
  const saving = useRef(Promise.resolve());
  useEffect(() => {
    api.config().then(setCfg).catch((e) => push("error", errorText(e)));
    // The sharing PC can change shared options here: show them as they are now.
    const un = listen<EngineEvent>("engine-event", (e) => {
      if (e.payload.type === "config_changed") api.config().then(setCfg).catch(() => {});
    });
    return () => {
      un.then((f) => f());
    };
  }, [push]);
  const update = useCallback(
    (mutate: (c: Config) => void) => {
      setCfg((prev) => {
        if (!prev) return prev;
        const next = structuredClone(prev);
        mutate(next);
        saving.current = saving.current.then(async () => {
          try {
            await api.saveConfig(next);
            onSaved?.();
          } catch (e) {
            push("error", errorText(e));
            setCfg(await api.config());
          }
        });
        return next;
      });
    },
    [push, onSaved],
  );
  return { cfg, update, reload: () => api.config().then(setCfg) };
}
