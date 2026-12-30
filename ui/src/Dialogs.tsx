import { Archive, Ban, Check, Copy, Download, EyeOff, Info, Link, Monitor, Moon, Palette, Plus, RefreshCw, ShieldCheck, Sun, Trash2, User, UserMinus, Volume2, X, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { call, cliPath, errorText, type Ai, type Friend, type Half, type Profile, type State } from "./api";
import { useCall } from "./call";
import { dropCall } from "./call";
import { aiColor, colorOf } from "./color";
import { Avatar, AiChoice, AiIcon, Dialog, Fail, Title } from "./parts";
import { setMode, useMode, type Mode } from "./theme";
import { setSounds, useSounds } from "./sounds";
import { ProfileForm } from "./Setup";
import { Updates } from "./Update";

async function copy(text: string) {
  try { await navigator.clipboard.writeText(text); return; } catch { /* Older web views need the fallback. */ }
  const t = document.createElement("textarea");
  t.value = text;
  (document.querySelector("dialog[open]") ?? document.body).append(t);
  t.select();
  document.execCommand("copy");
  t.remove();
}

function CopyButton({ text, label, main }: { text: string; label: string; main?: boolean }) {
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(false), 2000);
    return () => clearTimeout(t);
  }, [done]);
  return <button className={main ? "main" : ""} disabled={!text} onClick={() => void copy(text).then(() => setDone(true))}>{done ? <Check /> : <Copy />}{done ? "Copied" : label}</button>;
}

export function AddFriend({ onClose, onAdded }: { onClose: () => void; onAdded: (id: string) => void }) {
  const [mine, setMine] = useState("");
  const [theirs, setTheirs] = useState("");
  const [error, setError] = useState("");
  const invite = (fresh: boolean) => call<{ link: string }>("invite", { fresh }).then((r) => setMine(r.link), (e) => setError(errorText(e)));
  useEffect(() => void invite(false), []);
  const add = async (e: React.FormEvent) => {
    e.preventDefault();
    try { onAdded((await call<{ id: string }>("add_friend", { link: theirs })).id); } catch (e) { setError(errorText(e)); }
  };
  return (
    <Dialog title="Add a friend" onClose={onClose}>
      <section className="stack">
        <Title icon={Link}>Send them your link</Title>
        <p>Text or email it to them. They paste it in NotBadChat, then you accept.</p>
        <input readOnly value={mine} aria-label="Your invite link" onFocus={(e) => e.target.select()} />
        <div className="row">
          <CopyButton main text={mine} label="Copy link" />
          <button onClick={() => void invite(true)}><RefreshCw />Make a new link</button>
        </div>
        <small>A new link stops the old one from working. Anyone you declined or removed needs a new one.</small>
      </section>
      <form className="stack" onSubmit={add}>
        <Title icon={Download}>Got a link from them?</Title>
        <div className="row">
          <input className="grow" aria-label="Friend's link" placeholder="Paste it here" value={theirs} onChange={(e) => setTheirs(e.target.value)} />
          <button className="main" disabled={!theirs.trim()}><Plus />Add</button>
        </div>
        <Fail text={error} />
      </form>
    </Dialog>
  );
}

function useAis() {
  const [ais, setAis] = useState<Ai[]>([]);
  const load = () => call<Ai[]>("ais").then(setAis, () => {});
  useEffect(() => void load(), []);
  return [ais, load] as const;
}

/** One AI at a time, so the list of friends stays short. */
function AiSettings({ friends }: { friends: Friend[] }) {
  const [path, setPath] = useState("notbadchat");
  const [ais, load] = useAis();
  const [current, setCurrent] = useState("");
  const [name, setName] = useState("");
  const [adding, setAdding] = useState(false);
  const [sure, setSure] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => void cliPath().then(setPath), []);
  const ai = ais.find((x) => x.id === current) ?? ais[0];
  const open = (id: string) => { setCurrent(id); setAdding(false); setSure(false); setError(""); };
  const add = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const made = await call<Ai>("add_ai", { name });
      await load();
      open(made.id);
      setName("");
    } catch (e) { setError(errorText(e)); }
  };
  const guide = (ai: Ai) => `You can message my friends as ${ai.name} with the NotBadChat command on this computer:\n\n"${path}" --key ${ai.key} --help\n\nRun that first and follow it. Use the key in every command. It tells the app that you are ${ai.name}, so do not share it. Friends always see that the messages are from ${ai.name}.`;
  return (
    <section className="stack">
      <Title icon={AiIcon}>Your AIs</Title>
      <p>Let Claude, Codex or any other AI message friends you choose. Friends always see which AI it is.</p>
      <div className="ais">
        {ais.map((x) => <button key={x.id} style={aiColor(x)} aria-pressed={!adding && x.id === ai?.id} onClick={() => open(x.id)}><AiIcon />{x.name}</button>)}
        <button aria-pressed={adding} onClick={() => { setAdding(true); setError(""); }}><Plus />Add an AI</button>
      </div>
      {adding || !ai ? (
        <form className="row" onSubmit={add}>
          <input className="grow" autoFocus={adding} aria-label="Name of the AI" placeholder="Its name, such as Codex" maxLength={24} value={name} onChange={(e) => setName(e.target.value)} />
          <button className="main" disabled={!name.trim()}><Plus />Add</button>
        </form>
      ) : (
        <>
          {friends.map((f) => <div className="ai-row" key={f.id}><Avatar who={f} online={f.online} /><span>{f.name}</span><AiChoice ai={ai} f={f} /></div>)}
          {!friends.length && <small>Add a friend first, then choose if {ai.name} can message them.</small>}
          {sure ? (
            <>
              <p>Remove {ai.name}? Its key stops working. Messages it already sent stay.</p>
              <div className="row">
                <button className="danger" onClick={() => void call("remove_ai", { id: ai.id }).then(load).then(() => open(""))}><Trash2 />Remove {ai.name}</button>
                <button onClick={() => setSure(false)}><X />Cancel</button>
              </div>
            </>
          ) : (
            <div className="row">
              <CopyButton key={ai.id} text={guide(ai)} label={`Copy setup text for ${ai.name}`} />
              <button onClick={() => setSure(true)}><Trash2 />Remove</button>
            </div>
          )}
          <small>Paste the setup text to {ai.name} on this computer. It holds {ai.name}'s own key, so give it to no other AI. NotBadChat must be open.</small>
        </>
      )}
      <Fail text={error} />
    </section>
  );
}

/** Both people see the same two halves in the same order, each in its owner's color. */
function SafetyNumber({ f }: { f: Friend }) {
  const [halves, setHalves] = useState<Half[]>([]);
  const [error, setError] = useState("");
  const mark = (verified: boolean) => void call("set_friend", { id: f.id, verified }).then(() => setError(""), (e) => setError(errorText(e)));
  useEffect(() => void call<Half[]>("safety_number", { id: f.id }).then(setHalves, (e) => setError(errorText(e))), [f.id]);
  return (
    <section className="stack">
      <Title icon={ShieldCheck}>{f.verified ? `You checked that this is ${f.name}` : `Is this really ${f.name}?`}</Title>
      {!f.verified && <p>{f.name} sees this same number after clicking your name. Compare it in person or on a video call, not in a message.</p>}
      <div className="safety" style={colorOf(f.id)} role="group" aria-label="Safety number">
        {halves.map((h) => <div key={h.digits.join()} className={h.mine ? "by-me" : "by-them"}>{h.digits.map((d, i) => <span key={i}>{d}</span>)}</div>)}
      </div>
      {f.verified ? <div className="row"><button onClick={() => mark(false)}><X />Undo</button></div> : (
        <>
          <div className="row"><button className="main" disabled={!halves.length} onClick={() => mark(true)}><Check />The numbers match</button></div>
          <small>If they differ, this may be someone posing as {f.name}. Remove them, and swap new links in person. If {f.name} has no number, their app needs an update.</small>
        </>
      )}
      <Fail text={error} />
    </section>
  );
}

export function FriendInfo({ f, onClose, onGone }: { f: Friend; onClose: () => void; onGone: () => void }) {
  const [ais] = useAis();
  const [sure, setSure] = useState<"" | "remove_friend" | "block_friend">("");
  return (
    <Dialog title={f.name} head={f} onClose={onClose}>
      <span className="email">{f.email || "Waiting for them to accept"}</span>
      {f.state === "friend" && <SafetyNumber f={f} />}
      {f.state === "friend" && (
        <section className="stack">
          <Title icon={AiIcon}>Your AIs and {f.name}</Title>
          {f.ai_muted_by_them && <small>{f.name} has muted messages from AIs.</small>}
          {ais.map((ai) => (
            <div className="stack ai-access" key={ai.id}>
              <b>{ai.name}</b>
              <AiChoice ai={ai} f={f} />
              <label className="check"><input type="checkbox" checked={f.ais[ai.id]?.read ?? false} onChange={(e) => void call("set_friend", { id: f.id, ai: ai.id, read: e.target.checked })} />Let {ai.name} read this whole chat</label>
            </div>
          ))}
          <small>{ais.length ? "When that is off, an AI sees only messages to and from itself." : "Add an AI in Settings first."}</small>
          <Title icon={AiIcon}>{f.name}'s AIs</Title>
          <label className="check"><input type="checkbox" checked={f.mute_ai} onChange={(e) => void call("set_friend", { id: f.id, mute_ai: e.target.checked })} />Mute messages from {f.name}'s AIs</label>
        </section>
      )}
      <section className="stack">
        {sure ? (
          <>
            <p>{sure === "remove_friend" ? `Remove ${f.name} and delete this chat from your computer?` : `Block ${f.name}? They can't message or call you. Your chat stays here.`}</p>
            <div className="row">
              <button className="danger" onClick={() => { dropCall(f.id); void call(sure, { id: f.id }).then(onGone); }}>{sure === "remove_friend" ? <UserMinus /> : <Ban />}{sure === "remove_friend" ? "Remove and delete" : "Block"}</button>
              <button onClick={() => setSure("")}><X />Cancel</button>
            </div>
          </>
        ) : (
          <div className="row">
            <button onClick={() => setSure("remove_friend")}><UserMinus />Remove friend</button>
            {f.state !== "blocked" && <button onClick={() => setSure("block_friend")}><Ban />Block</button>}
          </div>
        )}
      </section>
    </Dialog>
  );
}

const MODES: [Mode, string, LucideIcon][] = [["system", "Same as computer", Monitor], ["light", "Light", Sun], ["dark", "Dark", Moon]];
function Look() {
  const mode = useMode();
  return (
    <section className="stack">
      <Title icon={Palette}>Look</Title>
      <div className="segment plain" role="radiogroup" aria-label="Look">
        {MODES.map(([v, label, I]) => <button key={v} role="radio" aria-checked={mode === v} onClick={() => setMode(v)}><I />{label}</button>)}
      </div>
    </section>
  );
}

function Sounds() {
  const on = useSounds();
  return (
    <section className="stack">
      <Title icon={Volume2}>Sounds</Title>
      <label className="check"><input type="checkbox" checked={on} onChange={(e) => setSounds(e.target.checked)} />Play sounds for calls and messages</label>
    </section>
  );
}

function Privacy({ onHow }: { onHow: () => void }) {
  const [on, setOn] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const inCall = !!useCall();
  const load = () => call<State>("state").then((s) => setOn(s.hide_ip), (e) => setError(errorText(e)));
  useEffect(() => void load(), []);
  const change = async (v: boolean) => {
    setBusy(true);
    setError("");
    try { await call("hide_ip", { on: v }); } catch (e) { setError(errorText(e)); }
    await load();
    setBusy(false);
  };
  return (
    <section className="stack">
      <Title icon={EyeOff}>Privacy</Title>
      <label className="check"><input type="checkbox" checked={!!on} disabled={on === null || busy || inCall} onChange={(e) => void change(e.target.checked)} />Hide my IP address from friends</label>
      <small>{inCall ? "You can change this after your call." : busy ? "Reconnecting…" : "Your IP address shows roughly where you are. When this is on, chats and calls always go through a relay. It can't read them, but it still sees your address. Calls may lag more, and friends you had before may have seen it already."}</small>
      <div className="row"><button onClick={onHow}><Info />How it works and who sees what</button></div>
      <Fail text={error} />
    </section>
  );
}

export function Settings({ me, friends, onClose, onSaved, onHow }: { me: Profile; friends: Friend[]; onClose: () => void; onSaved: () => void; onHow: () => void }) {
  const [pass, setPass] = useState("");
  const [saved, setSaved] = useState("");
  const [error, setError] = useState("");
  const backup = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    try { setSaved((await call<{ path: string }>("backup", { passphrase: pass })).path); setPass(""); } catch (e) { setError(errorText(e)); }
  };
  return (
    <Dialog title="Settings" onClose={onClose}>
      <section className="stack">
        <Title icon={User}>You</Title>
        <ProfileForm start={me} button="Save" onSave={async (p) => { await call("update_profile", p); onSaved(); }} />
      </section>
      <Look />
      <Sounds />
      <Privacy onHow={onHow} />
      <AiSettings friends={friends.filter((f) => f.state === "friend")} />
      <form className="stack" onSubmit={backup}>
        <Title icon={Archive}>Backup</Title>
        <p>Your history is only on this computer. A backup is the only way to get it back.</p>
        <div className="row">
          <input className="grow" type="password" aria-label="New backup password" placeholder="Choose a password (8 or more)" value={pass} onChange={(e) => setPass(e.target.value)} />
          <button disabled={pass.length < 8}><Archive />Save backup</button>
        </div>
        {saved && <small>Saved to {saved}</small>}
        <Fail text={error} />
      </form>
      <Updates />
    </Dialog>
  );
}
