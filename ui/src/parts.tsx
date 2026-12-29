import { useEffect, useRef, type ReactNode } from "react";
import type { Claude, Friend } from "./api";
import { call } from "./api";

export function Avatar({ who, size = 32, online }: { who: { name: string; avatar: string }; size?: number; online?: boolean }) {
  return (
    <span className="avatar" style={{ width: size, height: size, fontSize: size * 0.42 }} aria-hidden>
      {who.avatar.startsWith("data:image/") ? <img src={who.avatar} alt="" /> : (who.name.trim()[0] ?? "?").toUpperCase()}
      {online !== undefined && <i className={online ? "dot on" : "dot"} />}
    </span>
  );
}

export function Dialog({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  return (
    <dialog ref={ref} onClose={onClose} onMouseDown={(e) => e.target === ref.current && ref.current?.close()} aria-label={title}>
      <div className="dialog">
        <header>
          <h2>{title}</h2>
          <button onClick={() => ref.current?.close()}>Close</button>
        </header>
        {children}
      </div>
    </dialog>
  );
}

const CHOICES: [Claude, string][] = [["off", "Off"], ["ask", "Ask me first"], ["send", "Send freely"]];
export function ClaudeChoice({ f }: { f: Friend }) {
  return (
    <div className="segment" role="radiogroup" aria-label={`Claude and ${f.name}`}>
      {CHOICES.map(([v, label]) => (
        <button key={v} role="radio" aria-checked={f.claude === v} onClick={() => void call("set_friend", { id: f.id, claude: v })}>{label}</button>
      ))}
    </div>
  );
}

export const Fail = ({ text }: { text: string }) => (text ? <p className="error" role="alert">{text}</p> : null);
