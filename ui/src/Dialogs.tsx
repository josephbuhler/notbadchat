import { Archive, Ban, Check, Copy, Download, Link, Plus, RefreshCw, User, UserMinus, X } from "lucide-react";
import { useEffect, useState } from "react";
import { call, cliPath, errorText, type Friend, type Profile } from "./api";
import { Avatar, ClaudeChoice, ClaudeIcon, Dialog, Fail, Title } from "./parts";
import { ProfileForm } from "./Setup";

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

export function FriendInfo({ f, onClose, onGone }: { f: Friend; onClose: () => void; onGone: () => void }) {
  const [sure, setSure] = useState<"" | "remove_friend" | "block_friend">("");
  return (
    <Dialog title={f.name} head={f} onClose={onClose}>
      <span className="email">{f.email || "Waiting for them to accept"}</span>
      {f.state === "friend" && (
        <section className="stack">
          <Title icon={ClaudeIcon}>Your Claude and {f.name}</Title>
          <ClaudeChoice f={f} />
          <label className="check"><input type="checkbox" checked={f.claude_read} onChange={(e) => void call("set_friend", { id: f.id, claude_read: e.target.checked })} />Let Claude read this whole chat</label>
          <small>{f.claude_muted_by_them ? `${f.name} has muted your Claude.` : "When this is off, Claude sees only messages to and from Claude."}</small>
          <label className="check"><input type="checkbox" checked={f.mute_claude} onChange={(e) => void call("set_friend", { id: f.id, mute_claude: e.target.checked })} />Mute {f.name}'s Claude</label>
        </section>
      )}
      <section className="stack">
        {sure ? (
          <>
            <p>{sure === "remove_friend" ? `Remove ${f.name} and delete this chat from your computer?` : `Block ${f.name}? They can't message or call you. Your chat stays here.`}</p>
            <div className="row">
              <button className="danger" onClick={() => void call(sure, { id: f.id }).then(onGone)}>{sure === "remove_friend" ? <UserMinus /> : <Ban />}{sure === "remove_friend" ? "Remove and delete" : "Block"}</button>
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

export function Settings({ me, friends, onClose, onSaved }: { me: Profile; friends: Friend[]; onClose: () => void; onSaved: () => void }) {
  const [path, setPath] = useState("notbadchat");
  const [pass, setPass] = useState("");
  const [saved, setSaved] = useState("");
  const [error, setError] = useState("");
  useEffect(() => void cliPath().then(setPath), []);
  const list = friends.filter((f) => f.state === "friend");
  const guide = `You can message my friends as Claude with the NotBadChat command on this computer:\n\n"${path}" --help\n\nRun that first and follow it. Friends always see that the messages are from Claude.`;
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
      <section className="stack">
        <Title icon={ClaudeIcon}>Claude</Title>
        <p>Choose who Claude can message. Friends always see it is Claude, not you.</p>
        {list.map((f) => <div className="claude-row" key={f.id}><Avatar who={f} online={f.online} /><span>{f.name}</span><ClaudeChoice f={f} /></div>)}
        {!list.length && <small>Add a friend first.</small>}
        <CopyButton text={guide} label="Copy setup text for Claude" />
        <small>Paste it to Claude on this computer. NotBadChat must be open.</small>
      </section>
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
    </Dialog>
  );
}
