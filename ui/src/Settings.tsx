import { Archive, ArrowLeft, Camera, Check, ChevronRight, CircleArrowUp, EyeOff, Monitor, Moon, Palette, Plus, Sun, Trash2, User, X, type LucideIcon } from "lucide-react";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { call, cliPath, errorText, prepareAvatar, type Ai, type Friend, type Profile, type State } from "./api";
import { useCall } from "./call";
import { aiColor } from "./color";
import { AiAvatar, AiChoice, AiIcon, Avatar, CopyButton, Fail, IconButton, Modal, Row, Switch, useAis } from "./parts";
import { setSounds, useSounds } from "./sounds";
import { setMode, useMode, type Mode } from "./theme";
import { Updates } from "./Update";

const PAGES = [
  ["you", "You", User], ["look", "Look and sound", Palette], ["privacy", "Privacy", EyeOff],
  ["ais", "Your AIs", AiIcon], ["backup", "Backup", Archive], ["updates", "Updates", CircleArrowUp],
] as const satisfies readonly (readonly [string, string, LucideIcon])[];
type PageId = (typeof PAGES)[number][0];

export function Settings({ me, friends, onClose, onSaved, onHow }: { me: Profile; friends: Friend[]; onClose: () => void; onSaved: () => void; onHow: () => void }) {
  const [page, setPage] = useState<PageId>("you");
  // Pressing "Your AIs" while one is open goes back to the list.
  const [visit, setVisit] = useState(0);
  return (
    <Modal label="Settings" onClose={onClose}>
      {(close) => (
        <div className="settings">
          <nav aria-label="Settings pages">
            <h1>Settings</h1>
            {PAGES.map(([id, label, I]) => <button key={id} aria-current={page === id ? "page" : undefined} onClick={() => { setPage(id); setVisit(visit + 1); }}><I />{label}</button>)}
          </nav>
          {page === "you" && <Page title="You" close={close}><You me={me} onSaved={onSaved} /></Page>}
          {page === "look" && <Page title="Look and sound" close={close}><Look /></Page>}
          {page === "privacy" && <Page title="Privacy" close={close}><Privacy onHow={onHow} /></Page>}
          {page === "ais" && <Ais key={visit} friends={friends.filter((f) => f.state === "friend")} close={close} />}
          {page === "backup" && <Page title="Backup" close={close}><Backup /></Page>}
          {page === "updates" && <Page title="Updates" close={close}><Updates /></Page>}
        </div>
      )}
    </Modal>
  );
}

/** `ai` gives the top of the page that AI's color and a way back to the list. */
function Page({ title, close, ai, back, children }: { title: string; close: () => void; ai?: Ai; back?: () => void; children: ReactNode }) {
  return (
    <section className="dialog" aria-label={title}>
      <header className={ai ? "ai" : ""} style={ai && aiColor(ai)}>
        {back && <IconButton icon={ArrowLeft} label="Back" onClick={back} />}
        <h2>{title}</h2>
        <IconButton icon={X} label="Close" onClick={close} />
      </header>
      <div className="body">{children}</div>
    </section>
  );
}

function You({ me, onSaved }: { me: Profile; onSaved: () => void }) {
  const [p, setP] = useState(me);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const changed = p.name !== me.name || p.email !== me.email || p.avatar !== me.avatar;
  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try { await call("update_profile", p); onSaved(); } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };
  const photo = async (f?: File) => {
    if (f) try { const avatar = await prepareAvatar(f); setP((p) => ({ ...p, avatar })); } catch (e) { setError(errorText(e)); }
  };
  return (
    <form className="stack form" onSubmit={save}>
      <div className="photo">
        <Avatar who={p} size={88} />
        <label className="button"><Camera />{p.avatar ? "Change photo" : "Add a photo"}<input type="file" accept="image/*" hidden onChange={(e) => void photo(e.target.files?.[0])} /></label>
      </div>
      <label className="field">Name<input aria-label="Your name" value={p.name} maxLength={60} autoComplete="name" onChange={(e) => setP({ ...p, name: e.target.value })} /></label>
      <label className="field">Email<input aria-label="Your email" type="email" value={p.email} maxLength={100} autoComplete="email" onChange={(e) => setP({ ...p, email: e.target.value })} /></label>
      <small>Your friends see your name, email and photo.</small>
      <Fail text={error} />
      <div className="row"><button className="main" disabled={busy || !changed || !p.name.trim() || !p.email.trim()}><Check />Save</button></div>
    </form>
  );
}

const LIGHT = ["#ffffff", "#111111"], DARK = ["#161616", "#f4f4f4"];
const MODES: [Mode, string, LucideIcon, string, string, string][] = [
  ["system", "Same as computer", Monitor, LIGHT[0], DARK[0], DARK[1]], ["light", "Light", Sun, LIGHT[0], LIGHT[0], LIGHT[1]], ["dark", "Dark", Moon, DARK[0], DARK[0], DARK[1]],
];
function Look() {
  const mode = useMode(), sounds = useSounds();
  return (
    <>
      <div className="looks" role="radiogroup" aria-label="Look">
        {MODES.map(([v, label, I, a, b, c]) => <button key={v} role="radio" aria-checked={mode === v} onClick={() => setMode(v)}><i style={{ "--a": a, "--b": b, "--c": c } as CSSProperties} /><span><I />{label}</span></button>)}
      </div>
      <div className="rows">
        <Row title="Sounds" note="For calls and new messages."><Switch label="Play sounds for calls and messages" on={sounds} set={setSounds} /></Row>
      </div>
    </>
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
    <>
      <div className="rows">
        <Row title="Hide my IP address from friends" note={inCall ? "You can change this after your call." : busy ? "Reconnecting…" : "Your IP address shows roughly where you are. When this is on, chats and calls always go through a relay. It can't read them, but it still sees your address. Calls may lag more, and friends you had before may have seen it already."}>
          <Switch label="Hide my IP address from friends" on={!!on} disabled={on === null || busy || inCall} set={change} />
        </Row>
        <button className="setting" onClick={onHow}><span><b>How it works and who sees what</b><small>What friends, AIs and others can and can't see.</small></span><ChevronRight /></button>
      </div>
      <Fail text={error} />
    </>
  );
}

function reach(ai: Ai, friends: Friend[]) {
  const names = friends.filter((f) => (f.ais[ai.id]?.send ?? "off") !== "off").map((f) => f.name);
  if (!names.length) return "Can't message anyone yet";
  return names.length > 3 ? `Can message ${names.length} friends` : `Can message ${new Intl.ListFormat("en", { style: "long" }).format(names)}`;
}

/** The list of AIs, or one of them. */
function Ais({ friends, close }: { friends: Friend[]; close: () => void }) {
  const [ais, load] = useAis();
  const [current, setCurrent] = useState("");
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const ai = ais.find((x) => x.id === current);
  if (ai) return <OneAi ai={ai} friends={friends} close={close} back={() => setCurrent("")} reload={load} />;
  const add = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    try {
      const made = await call<Ai>("add_ai", { name });
      await load();
      setCurrent(made.id);
      setAdding(false);
      setName("");
    } catch (e) { setError(errorText(e)); }
  };
  return (
    <Page title="Your AIs" close={close}>
      <p>Let Claude, Codex or any other AI message friends you choose. Friends always see which AI it is.</p>
      <div className="rows">
        {ais.map((x) => <button key={x.id} className="setting" onClick={() => setCurrent(x.id)}><AiAvatar ai={x} /><span><b>{x.name}</b><small>{reach(x, friends)}</small></span><ChevronRight /></button>)}
      </div>
      {adding ? (
        <form className="row" onSubmit={add}>
          <input className="grow" autoFocus aria-label="Name of the AI" placeholder="Its name, such as Codex" maxLength={24} value={name} onChange={(e) => setName(e.target.value)} />
          <button className="main" disabled={!name.trim()}><Plus />Add</button>
          <IconButton icon={X} label="Cancel" onClick={() => { setAdding(false); setName(""); setError(""); }} />
        </form>
      ) : <div className="row"><button onClick={() => setAdding(true)}><Plus />Add an AI</button></div>}
      <Fail text={error} />
    </Page>
  );
}

function OneAi({ ai, friends, close, back, reload }: { ai: Ai; friends: Friend[]; close: () => void; back: () => void; reload: () => Promise<unknown> }) {
  const [path, setPath] = useState("notbadchat");
  const [sure, setSure] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => void cliPath().then(setPath), []);
  const guide = `You can message my friends as ${ai.name} with the NotBadChat command on this computer:\n\n"${path}" --key ${ai.key} --help\n\nRun that first and follow it. Use the key in every command. It tells the app that you are ${ai.name}, so do not share it. Friends always see that the messages are from ${ai.name}.`;
  const remove = async () => {
    try { await call("remove_ai", { id: ai.id }); await reload(); back(); } catch (e) { setError(errorText(e)); }
  };
  return (
    <Page title={ai.name} ai={ai} close={close} back={back}>
      <div className="rows">
        <Row title={`Connect ${ai.name}`} note={`Paste the setup text to ${ai.name} on this computer. It holds ${ai.name}'s own key, so give it to no other AI. NotBadChat must be open.`}><CopyButton text={guide} label="Copy setup text" /></Row>
      </div>
      <section>
        <h3>Who {ai.name} can message</h3>
        <div className="rows">
          {friends.map((f) => <Row key={f.id} icon={<Avatar who={f} online={f.online} />} title={f.name}><AiChoice ai={ai} f={f} /></Row>)}
        </div>
        {!friends.length && <p>Add a friend first, then choose if {ai.name} can message them.</p>}
      </section>
      <div className="rows">
        <Row title={sure ? `Remove ${ai.name}?` : `Remove ${ai.name}`} note="Its key stops working. Messages it already sent stay.">
          {sure && <button onClick={() => setSure(false)}>Cancel</button>}
          <button className="danger" onClick={() => (sure ? void remove() : setSure(true))}><Trash2 />{sure ? "Yes, remove" : "Remove"}</button>
        </Row>
      </div>
      <Fail text={error} />
    </Page>
  );
}

function Backup() {
  const [pass, setPass] = useState("");
  const [saved, setSaved] = useState("");
  const [error, setError] = useState("");
  const backup = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    try { setSaved((await call<{ path: string }>("backup", { passphrase: pass })).path); setPass(""); } catch (e) { setError(errorText(e)); }
  };
  return (
    <form className="stack form" onSubmit={backup}>
      <p>Your history is only on this computer. A backup is the only way to get it back.</p>
      <label className="field">Password for this backup<input type="password" aria-label="New backup password" placeholder="8 characters or more" value={pass} onChange={(e) => setPass(e.target.value)} /></label>
      <small>You need it to restore. Nobody can reset it for you.</small>
      <div className="row"><button className="main" disabled={pass.length < 8}><Archive />Save backup</button></div>
      {saved && <small>Saved to {saved}</small>}
      <Fail text={error} />
    </form>
  );
}
