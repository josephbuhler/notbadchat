import { Ban, Check, Download, Link, Plus, RefreshCw, ShieldCheck, UserMinus, X } from "lucide-react";
import { useEffect, useState } from "react";
import { call, errorText, type Friend, type Half } from "./api";
import { dropCall } from "./call";
import { colorOf } from "./color";
import { AiAvatar, AiChoice, AiIcon, CopyButton, Dialog, Fail, IconButton, IpNote, Row, Switch, Title, useAis } from "./parts";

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
        <div className="row">
          <input readOnly className="grow" value={mine} aria-label="Your invite link" onFocus={(e) => e.target.select()} />
          <CopyButton icon text={mine} label="Copy link" />
          <IconButton icon={RefreshCw} label="Make a new link" onClick={() => void invite(true)} />
        </div>
        <small>A new link stops the old one from working. Anyone you declined or removed needs a new one.</small>
      </section>
      <form className="stack" onSubmit={add}>
        <Title icon={Download}>Got a link from them?</Title>
        <div className="row">
          <input className="grow" aria-label="Friend's link" placeholder="Paste it here" value={theirs} onChange={(e) => setTheirs(e.target.value)} />
          <button className="main" disabled={!theirs.trim()}><Plus />Agree and add</button>
        </div>
        <IpNote />
        <Fail text={error} />
      </form>
    </Dialog>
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
            <div className="rows" key={ai.id}>
              <Row icon={<AiAvatar ai={ai} />} title={ai.name}><AiChoice ai={ai} f={f} /></Row>
              <Row title={`Let ${ai.name} read this whole chat`}><Switch label={`Let ${ai.name} read this whole chat`} on={f.ais[ai.id]?.read ?? false} set={(read) => call("set_friend", { id: f.id, ai: ai.id, read })} /></Row>
            </div>
          ))}
          <small>{ais.length ? "When that is off, an AI sees only messages to and from itself." : "Add an AI in Settings first."}</small>
          <Title icon={AiIcon}>{f.name}'s AIs</Title>
          <div className="rows">
            <Row title={`Mute messages from ${f.name}'s AIs`}><Switch label={`Mute messages from ${f.name}'s AIs`} on={f.mute_ai} set={(mute_ai) => call("set_friend", { id: f.id, mute_ai })} /></Row>
          </div>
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
