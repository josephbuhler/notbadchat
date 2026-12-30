import { useEffect, useRef, type ReactNode } from "react";
import { Bot, Hand, Power, Send, ShieldCheck, X, type LucideIcon } from "lucide-react";
import type { Ai, AiSend, Friend } from "./api";
import { call } from "./api";
import { Bar } from "./Bar";
import { aiColor, colorOf } from "./color";

/** Friends are in their color, and hollow while offline. Someone with no id is you, in ink. */
export function Avatar({ who, size = 40, online = true }: { who: { id?: string; name: string; avatar: string }; size?: number; online?: boolean }) {
  const kind = who.id ? (online ? "avatar" : "avatar away") : "avatar me";
  return (
    <span className={kind} style={{ width: size, height: size, fontSize: size * 0.42, ...(who.id ? colorOf(who.id) : {}) }} aria-hidden>
      {who.avatar.startsWith("data:image/") ? <img src={who.avatar} alt="" /> : [...who.name.trim()][0]?.toUpperCase()}
    </span>
  );
}

/** Two bubbles touching corner to corner, with nothing in between. */
export const Mark = () => <span className="mark" aria-hidden><i /><i /></span>;
export const Brand = () => <h1 className="brand"><Mark />NotBadChat</h1>;

/** An icon with no word beside it. The word becomes the tooltip and the name read aloud. */
export function IconButton({ icon: I, label, ...rest }: { icon: LucideIcon; label: string } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" {...rest} className={`icon ${rest.className ?? ""}`} aria-label={label} title={label}><I /></button>;
}

/** You compared safety numbers with this friend. */
export const Checked = ({ f }: { f: Friend }) => <span className="checked" role="img" aria-label={`You checked that this is ${f.name}`} title={`You checked that this is ${f.name}`}><ShieldCheck /></span>;

export const Title = ({ icon: I, children }: { icon: LucideIcon; children: ReactNode }) => <h3><I />{children}</h3>;

export function Dialog({ title, onClose, head, children }: { title: string; onClose: () => void; head?: Friend; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  return (
    <dialog ref={ref} onClose={onClose} onMouseDown={(e) => e.target === ref.current && ref.current?.close()} aria-label={title}>
      <Bar />
      <div className="dialog">
        <header className={head?.online ? "them" : ""} style={head && colorOf(head.id)}>
          {head && <Avatar who={head} size={56} online={head.online} />}
          <h2>{title}</h2>
          <IconButton icon={X} label="Close" onClick={() => ref.current?.close()} />
        </header>
        <div className="body">{children}</div>
      </div>
    </dialog>
  );
}

const CHOICES: [AiSend, string, LucideIcon][] = [["off", "Off", Power], ["ask", "Ask me first", Hand], ["send", "Send freely", Send]];
export const AiIcon = Bot;
export function AiChoice({ ai, f }: { ai: Ai; f: Friend }) {
  return (
    <div className="segment" role="radiogroup" aria-label={`${ai.name} and ${f.name}`} style={aiColor(ai)}>
      {CHOICES.map(([v, label, I]) => (
        <button key={v} role="radio" aria-checked={(f.ais[ai.id]?.send ?? "off") === v} onClick={() => void call("set_friend", { id: f.id, ai: ai.id, send: v })}><I />{label}</button>
      ))}
    </div>
  );
}

/** What both agree to when they become friends. */
export const IpNote = () => <small>You agree that you two can see each other's IP address, which shows roughly where you are. People who aren't your friends can't.</small>;

export const Fail = ({ text }: { text: string }) => (text ? <p className="error" role="alert">{text}</p> : null);
