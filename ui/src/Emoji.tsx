import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

// The ones people use most are first. All of them exist on Windows 10 and older Macs.
const EMOJI = [
  "👍", "❤️", "😂", "😮", "😢", "😡", "🔥", "🎉",
  "😊", "😍", "🥰", "😘", "😎", "🤩", "🥳", "😜",
  "🤣", "😭", "😅", "😏", "🙄", "😬", "😴", "🤔",
  "🤯", "😱", "🥺", "😤", "🤮", "💀", "🤡", "👀",
  "👏", "🙏", "💪", "🤝", "👌", "✌️", "👎", "💯",
];
const ACROSS = 8;

/** Opens beside the button that asked for it, and stays inside the window. */
export function EmojiPicker({ at, chosen, note, onPick, onClose }: { at: HTMLElement; chosen: string[]; note?: string; onPick: (e: string) => void; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: 0, top: 0 });
  useLayoutEffect(() => {
    const b = box.current!.getBoundingClientRect(), r = at.getBoundingClientRect();
    const bar = 48;
    const above = r.top - b.height - 8;
    setPlace({
      left: Math.max(8, Math.min(innerWidth - b.width - 8, r.left + r.width / 2 - b.width / 2)),
      top: above >= bar ? above : Math.min(innerHeight - b.height - 8, r.bottom + 8),
    });
    box.current!.querySelector("button")!.focus({ preventScroll: true });
  }, [at]);
  useEffect(() => {
    const down = (e: PointerEvent) => { const t = e.target as Node; if (!box.current?.contains(t) && !at.contains(t)) onClose(); };
    // The chat moved under it, so it no longer points at its message.
    const moved = (e: Event) => { if (!box.current?.contains(e.target as Node)) onClose(); };
    document.addEventListener("pointerdown", down, true);
    document.addEventListener("wheel", moved, true);
    window.addEventListener("resize", onClose);
    return () => {
      document.removeEventListener("pointerdown", down, true);
      document.removeEventListener("wheel", moved, true);
      window.removeEventListener("resize", onClose);
    };
  }, [at, onClose]);
  const key = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") { e.stopPropagation(); onClose(); at.focus(); return; }
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -ACROSS, ArrowDown: ACROSS }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = [...box.current!.querySelectorAll("button")];
    all[all.indexOf(document.activeElement as HTMLButtonElement) + step]?.focus();
  };
  return createPortal(
    <div className="emoji" role="dialog" aria-label="Pick a reaction" ref={box} style={place} onKeyDown={key}>
      <div>{EMOJI.map((e) => <button key={e} aria-pressed={chosen.includes(e)} onClick={() => onPick(e)}>{e}</button>)}</div>
      {note && <small>{note}</small>}
    </div>,
    document.body,
  );
}
