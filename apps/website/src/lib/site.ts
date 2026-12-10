export const REPO = "fabwaseem/flowkvm";
export const GITHUB = `https://github.com/${REPO}`;
export const RELEASES = `${GITHUB}/releases/latest`;
export const DISCORD = "https://discord.gg/hg7FWrExKN";
export const CHANGELOG = `${GITHUB}/blob/main/CHANGELOG.md`;
export const ROADMAP = `${GITHUB}/blob/main/ROADMAP.md`;
export const ISSUES = `${GITHUB}/issues`;

/** A file in public/, with the base path GitHub Pages serves the site under. */
export const asset = (path: string) => `${process.env.NEXT_PUBLIC_BASE_PATH ?? ""}${path}`;
