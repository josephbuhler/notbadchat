import { useSyncExternalStore } from "react";
import { setAppSounds } from "./api";

const KEY = "sounds";
const subs = new Set<() => void>();
let on = true;
try { on = localStorage.getItem(KEY) !== "off"; } catch { /* Sounds stay on. */ }

export function setSounds(v: boolean) {
  on = v;
  try { localStorage.setItem(KEY, v ? "on" : "off"); } catch { /* Still right until the app closes. */ }
  setAppSounds(v);
  subs.forEach((f) => f());
}
export const useSounds = () => useSyncExternalStore((f) => (subs.add(f), () => void subs.delete(f)), () => on);
export const startSounds = () => setAppSounds(on);
