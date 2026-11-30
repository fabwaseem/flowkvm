import { useEffect, useState } from "react";
import { api, type PeerOs } from "@/lib/api";

let cached: Promise<PeerOs> | null = null;

/** The OS this app runs on (fetched once). "windows" until known. */
export function useOs(): PeerOs {
  const [os, setOs] = useState<PeerOs>("windows");
  useEffect(() => {
    cached ??= api
      .uiInfo()
      .then((i) => i.os)
      .catch(() => "windows" as PeerOs);
    let alive = true;
    cached.then((o) => alive && setOs(o));
    return () => {
      alive = false;
    };
  }, []);
  return os;
}
