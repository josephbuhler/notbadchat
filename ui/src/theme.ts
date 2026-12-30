import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useSyncExternalStore } from "react";

export type Mode = "system" | "light" | "dark";
const KEY = "mode";
const dark = matchMedia("(prefers-color-scheme: dark)");
const subs = new Set<() => void>();
let mode: Mode = "system";
try { const m = localStorage.getItem(KEY); if (m === "light" || m === "dark") mode = m; } catch { /* Follow the computer. */ }

// While the window grows, the page is a moment late, and what is behind it shows. So that is given the page's color: --bg, or a caller's.
let caller: string | undefined;
function paintBehind() {
  const color = caller ?? (document.documentElement.dataset.theme === "dark" ? "#161616" : "#ffffff");
  // The popup is see-through around its corners.
  if (isTauri() && getCurrentWindow().label === "main") void getCurrentWebviewWindow().setBackgroundColor(color as `#${string}`).catch(() => {});
}
export function behindCall(color?: string) { caller = color; paintBehind(); }

function show() {
  document.documentElement.dataset.theme = mode === "system" ? (dark.matches ? "dark" : "light") : mode;
  paintBehind();
}

/** The window's edge and menus belong to the computer, so it is told too. */
const titleBar = () => { if (isTauri()) void getCurrentWindow().setTheme(mode === "system" ? null : mode).catch(() => {}); };

export function setMode(m: Mode) {
  mode = m;
  try { localStorage.setItem(KEY, m); } catch { /* Still right until the app closes. */ }
  show();
  titleBar();
  subs.forEach((f) => f());
}
export const useMode = () => useSyncExternalStore((f) => (subs.add(f), () => void subs.delete(f)), () => mode);

dark.addEventListener("change", show);
show();
if (mode !== "system") titleBar();
