import { useEffect, useRef, useState, type ReactNode } from "react";
import { Bot, Check, ChevronDown, Copy, ShieldCheck, X, type LucideIcon } from "lucide-react";
import type { Ai, AiLabel, AiSend, Friend } from "./api";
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

/** Green while a friend is online, red while offline. A word beside it says the same. */
export const Dot = ({ on }: { on: boolean }) => <i className={on ? "dot on" : "dot"} aria-hidden />;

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

/** The window's own bar stays in reach above whatever is open. */
export function Modal({ label, onClose, children }: { label: string; onClose: () => void; children: (close: () => void) => ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  // Focus goes to the dialog itself. Its first button is Minimize, which nobody should press by accident.
  useEffect(() => { ref.current?.showModal(); ref.current?.focus(); }, []);
  const close = () => ref.current?.close();
  return (
    <dialog ref={ref} tabIndex={-1} onClose={onClose} onMouseDown={(e) => e.target === ref.current && close()} aria-label={label}>
      <Bar />
      {children(close)}
    </dialog>
  );
}

export function Dialog({ title, onClose, head, children }: { title: string; onClose: () => void; head?: Friend; children: ReactNode }) {
  return (
    <Modal label={title} onClose={onClose}>
      {(close) => (
        <div className="dialog">
          <header className={head?.online ? "them" : ""} style={head && colorOf(head.id)}>
            {head && <Avatar who={head} size={56} online={head.online} />}
            <h2>{title}</h2>
            <IconButton icon={X} label="Close" onClick={close} />
          </header>
          <div className="body">{children}</div>
        </div>
      )}
    </Modal>
  );
}

/** One setting: what it is on the left, its control on the right. Goes inside a .rows. */
export const Row = ({ icon, title, note, children }: { icon?: ReactNode; title: ReactNode; note?: ReactNode; children?: ReactNode }) => (
  <div className="setting">{icon}<span><b>{title}</b>{note && <small>{note}</small>}</span>{children}</div>
);

/** Shows the new choice at once, and goes back to the saved one if saving fails. */
function useChoice<T>(saved: T, save: (v: T) => unknown) {
  const [v, setV] = useState(saved);
  useEffect(() => setV(saved), [saved]);
  return [v, (next: T) => { setV(next); void Promise.resolve(save(next)).catch(() => setV(saved)); }] as const;
}

export function Switch({ label, on, set, disabled }: { label: string; on: boolean; set: (on: boolean) => unknown; disabled?: boolean }) {
  const [v, choose] = useChoice(on, set);
  return <input type="checkbox" role="switch" className="switch" aria-label={label} checked={v} disabled={disabled} onChange={(e) => choose(e.target.checked)} />;
}

export const AiIcon = Bot;
export const AiAvatar = ({ ai }: { ai: AiLabel }) => <span className="avatar ai" style={aiColor(ai)} aria-hidden><AiIcon /></span>;

export function useAis() {
  const [ais, setAis] = useState<Ai[]>([]);
  const load = () => call<Ai[]>("ais").then(setAis, () => {});
  useEffect(() => void load(), []);
  return [ais, load] as const;
}

const CHOICES: [AiSend, string][] = [["off", "Off"], ["ask", "Ask me first"], ["send", "Send freely"]];
export function AiChoice({ ai, f }: { ai: Ai; f: Friend }) {
  const [v, choose] = useChoice<AiSend>(f.ais[ai.id]?.send ?? "off", (send) => call("set_friend", { id: f.id, ai: ai.id, send }));
  return (
    <label className={v === "off" ? "pick off" : "pick"}>
      <select aria-label={`${ai.name} and ${f.name}`} value={v} onChange={(e) => choose(e.target.value as AiSend)}>
        {CHOICES.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
      </select>
      <ChevronDown />
    </label>
  );
}

async function copy(text: string) {
  try { await navigator.clipboard.writeText(text); return; } catch { /* Older web views need the fallback. */ }
  const t = document.createElement("textarea");
  t.value = text;
  (document.querySelector("dialog[open]") ?? document.body).append(t);
  t.select();
  document.execCommand("copy");
  t.remove();
}

export function CopyButton({ text, label, icon }: { text: string; label: string; icon?: boolean }) {
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(false), 2000);
    return () => clearTimeout(t);
  }, [done]);
  const go = () => void copy(text).then(() => setDone(true));
  if (icon) return <IconButton icon={done ? Check : Copy} label={done ? "Copied" : label} disabled={!text} onClick={go} />;
  return <button disabled={!text} onClick={go}>{done ? <Check /> : <Copy />}{done ? "Copied" : label}</button>;
}

/** What both agree to when they become friends. */
export const IpNote = () => <small>You agree that you two can see each other's IP address, which shows roughly where you are. People who aren't your friends can't.</small>;

export const Fail = ({ text }: { text: string }) => (text ? <p className="error" role="alert">{text}</p> : null);
