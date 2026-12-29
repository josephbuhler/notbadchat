import type { CSSProperties } from "react";

// None of these are orange, which is Claude, red, which ends or deletes, or the pink of the app icon. Ink reads clearly on every one.
const COLORS = ["#bda6ff", "#ffd23f", "#74e0ae", "#8fc7ff", "#cdea55", "#62dbe6"];
const KEY = "colors";
let map: Record<string, number> = {};
try { map = JSON.parse(localStorage.getItem(KEY) ?? "{}"); } catch { /* Colors are picked again. */ }

/** Gives each friend a color of their own and keeps it. Colors repeat only when there are more friends than colors. */
export function assignColors(ids: string[]) {
  const fresh = ids.filter((id) => !(id in map));
  const gone = Object.keys(map).filter((id) => !ids.includes(id));
  if (!fresh.length && !gone.length) return;
  for (const id of gone) delete map[id];
  for (const id of fresh) {
    const used = COLORS.map((_, i) => Object.values(map).filter((n) => n === i).length);
    map[id] = used.indexOf(Math.min(...used));
  }
  try { localStorage.setItem(KEY, JSON.stringify(map)); } catch { /* Still right until the app closes. */ }
}

/** Put on any element about a friend. Everything inside can then use var(--them). */
export const colorOf = (id: string) => ({ "--them": COLORS[map[id] ?? 0] }) as CSSProperties;
