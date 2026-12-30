import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { useCall } from "./call";
import { colorOf } from "./color";
import { Brand } from "./parts";

const mac = navigator.userAgent.includes("Mac");
// A browser is only used for tests and screenshots, and shows the Windows buttons.
const buttons = navigator.userAgent.includes("Windows") || !isTauri();
const act = (f: (w: ReturnType<typeof getCurrentWindow>) => Promise<void>) => () => { if (isTauri()) void f(getCurrentWindow()); };

/**
 * The app's own title bar. Drag it to move the window, double-click it to maximize. A Mac draws its three buttons on it.
 * An open dialog blocks everything outside itself, so each dialog holds a bar of its own in the same place.
 */
export function Bar() {
  const [big, setBig] = useState(false);
  const [hover, setHover] = useState(false);
  const now = useCall(), c = now?.phase === "ringing" || now?.small ? null : now;
  useEffect(() => {
    if (!isTauri() || !buttons) return;
    const w = getCurrentWindow();
    const look = () => void w.isMaximized().then(setBig, () => {});
    look();
    const uns = [w.onResized(look), listen<boolean>("maximize-hover", (e) => setHover(e.payload))];
    return () => uns.forEach((u) => void u.then((f) => f()));
  }, []);
  return (
    <header className={`bar${mac ? " mac" : ""}${c ? " in-call" : ""}`} style={c ? colorOf(c.peer) : undefined} data-tauri-drag-region="deep" onClick={(e) => e.stopPropagation()}>
      <Brand />
      {buttons && (
        <div>
          <button tabIndex={-1} aria-label="Minimize" onClick={act((w) => w.minimize())}><svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg></button>
          <button tabIndex={-1} className={hover ? "hover" : ""} aria-label={big ? "Restore window" : "Maximize"} onClick={act((w) => w.toggleMaximize())}>
            <svg viewBox="0 0 10 10"><path d={big ? "M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" : "M.5.5h9v9h-9z"} /></svg>
          </button>
          <button tabIndex={-1} className="shut" aria-label="Close window" onClick={act((w) => w.close())}><svg viewBox="0 0 10 10"><path d="M.5.5l9 9M9.5.5l-9 9" /></svg></button>
        </div>
      )}
    </header>
  );
}
