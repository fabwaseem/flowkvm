// Transfer progress panel shown outside the main window (src-tauri/src/popup.rs places it).
import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { TransferCard } from "@/components/Transfers";
import { api, type TransferView } from "@/lib/api";
import "./index.css";

/** Must match popup.rs LINGER_SECS. */
const LINGER_SECS = 6;

function Popup() {
  const [items, setItems] = useState<TransferView[]>([]);
  const [hidden, setHidden] = useState<Set<string>>(new Set());
  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const v = await api.transfers();
        if (alive) setItems(v);
      } catch {
        /* the app is closing */
      }
    };
    tick();
    const t = setInterval(tick, 250);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, []);
  const shown = items
    // Same rule as TransferView::has_card: copied pictures only get a card when they fail.
    .filter((t) => !hidden.has(t.key) && (t.kind !== "image" || t.state === "failed" || t.state === "cancelled"))
    .filter((t) => t.state === "active" || (t.ended_secs_ago ?? 0) < LINGER_SECS)
    .slice(0, 3);
  return (
    <div className="flex flex-col gap-2 p-2" aria-live="polite">
      {shown.map((t) => (
        <TransferCard key={t.key} t={t} onClose={() => setHidden((h) => new Set(h).add(t.key))} />
      ))}
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Popup />
  </React.StrictMode>,
);
