import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type EngineEvent, type StatusSnapshot } from "./api";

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
      setError(String(e));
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

/** Engine status (1 s poll + immediate refresh on engine events) and toast notifications. */
export function useEngine() {
  const status = usePoll<StatusSnapshot>(api.status, 1000);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(1);
  const push = useCallback((kind: Toast["kind"], text: string) => {
    const id = nextId.current++;
    setToasts((t) => [...t.slice(-3), { id, kind, text }]);
    window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 5000);
  }, []);
  useEffect(() => {
    const un = listen<EngineEvent>("engine-event", (e) => {
      const ev = e.payload;
      status.refresh();
      if (ev.type === "error") push("error", ev.message);
      if (ev.type === "notice") push("info", ev.message);
      if (ev.type === "paired") push("success", `Paired with ${ev.name}`);
    });
    return () => {
      un.then((f) => f());
    };
  }, [push, status.refresh]);
  return { status: status.data, refresh: status.refresh, toasts, push };
}
