"use client";

import { useEffect, useState } from "react";
import { REPO, RELEASES } from "./site";

export type Os = "windows" | "mac" | "linux";

export type Asset = { name: string; url: string; size: number };

export type Release = {
  version: string | null;
  stars: number | null;
  assets: Record<"windows" | "msi" | "mac" | "deb" | "appimage" | "apk", Asset | null>;
};

const MATCH: Record<keyof Release["assets"], RegExp> = {
  windows: /_x64-setup\.exe$/,
  msi: /\.msi$/,
  mac: /\.dmg$/,
  deb: /\.deb$/,
  appimage: /\.AppImage$/,
  apk: /\.apk$/,
};

export const OS_LABEL: Record<Os, string> = { windows: "Windows", mac: "macOS", linux: "Linux" };

export function detectOs(): Os {
  if (typeof navigator === "undefined") return "windows";
  const ua = navigator.userAgent;
  if (/Mac OS X|Macintosh/.test(ua) && !/iPhone|iPad/.test(ua)) return "mac";
  if (/Linux|X11/.test(ua) && !/Android/.test(ua)) return "linux";
  return "windows";
}

const EMPTY: Release = {
  version: null,
  stars: null,
  assets: { windows: null, msi: null, mac: null, deb: null, appimage: null, apk: null },
};

let cache: Promise<Release> | null = null;

function load(): Promise<Release> {
  cache ??= Promise.all([
    fetch(`https://api.github.com/repos/${REPO}/releases/latest`).then((r) => (r.ok ? r.json() : null)),
    fetch(`https://api.github.com/repos/${REPO}`).then((r) => (r.ok ? r.json() : null)),
  ])
    .then(([rel, repo]) => {
      const list: { name: string; browser_download_url: string; size: number }[] = rel?.assets ?? [];
      const assets = { ...EMPTY.assets };
      for (const key of Object.keys(MATCH) as (keyof Release["assets"])[]) {
        const a = list.find((x) => MATCH[key].test(x.name));
        assets[key] = a ? { name: a.name, url: a.browser_download_url, size: a.size } : null;
      }
      return {
        version: rel?.tag_name ? String(rel.tag_name).replace(/^v/, "") : null,
        stars: typeof repo?.stargazers_count === "number" ? repo.stargazers_count : null,
        assets,
      };
    })
    .catch(() => EMPTY);
  return cache;
}

/** The newest release and the visitor's system, filled in after the page loads. */
export function useRelease() {
  const [release, setRelease] = useState<Release>(EMPTY);
  const [os, setOs] = useState<Os>("windows");
  useEffect(() => {
    setOs(detectOs());
    let live = true;
    load().then((r) => live && setRelease(r));
    return () => {
      live = false;
    };
  }, []);
  const primary = os === "mac" ? release.assets.mac : os === "linux" ? release.assets.deb : release.assets.windows;
  return { release, os, href: primary?.url ?? RELEASES, size: primary?.size ?? null };
}

export const mb = (bytes: number | null) => (bytes ? `${(bytes / 1048576).toFixed(1)} MB` : "");
