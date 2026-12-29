import { useEffect, useRef, type ReactNode } from "react";
import { Bot, Hand, Power, Send, X, type LucideIcon } from "lucide-react";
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

/** An icon with no word beside it. The word becomes the tooltip and the name read aloud. */
export function IconButton({ icon: I, label, ...rest }: { icon: LucideIcon; label: string } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" {...rest} className={`icon ${rest.className ?? ""}`} aria-label={label} title={label}><I /></button>;
}

export const Title = ({ icon: I, children }: { icon: LucideIcon; children: ReactNode }) => <h3><I />{children}</h3>;

export function Dialog({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  return (
    <dialog ref={ref} onClose={onClose} onMouseDown={(e) => e.target === ref.current && ref.current?.close()} aria-label={title}>
      <div className="dialog">
        <header>
          <h2>{title}</h2>
          <IconButton icon={X} label="Close" onClick={() => ref.current?.close()} />
        </header>
        {children}
      </div>
    </dialog>
  );
}

const CHOICES: [Claude, string, LucideIcon][] = [["off", "Off", Power], ["ask", "Ask me first", Hand], ["send", "Send freely", Send]];
export const ClaudeIcon = Bot;
export function ClaudeChoice({ f }: { f: Friend }) {
  return (
    <div className="segment" role="radiogroup" aria-label={`Claude and ${f.name}`}>
      {CHOICES.map(([v, label, I]) => (
        <button key={v} role="radio" aria-checked={f.claude === v} onClick={() => void call("set_friend", { id: f.id, claude: v })}><I />{label}</button>
      ))}
    </div>
  );
}

export const Fail = ({ text }: { text: string }) => (text ? <p className="error" role="alert">{text}</p> : null);
