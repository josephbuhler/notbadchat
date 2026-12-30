import { Check, RotateCw, Search as SearchIcon, Settings as Gear, UserPlus, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { call, errorText, installUpdate, onEvent, updateReady, type Friend, type Message, type Profile } from "./api";
import { Bar } from "./Bar";
import { onSignal, useCall } from "./call";
import { CallScreen } from "./CallScreen";
import { Chat } from "./Chat";
import { assignColors, colorOf } from "./color";
import { AddFriend, FriendInfo, Settings } from "./Dialogs";
import { Avatar, Fail, IconButton } from "./parts";
import { Setup } from "./Setup";
import "./theme";
import "@fontsource-variable/mona-sans/wdth.css";
import "./styles.css";

function subtitle(f: Friend) {
  if (f.state === "pending_out") return "Waiting for them to accept";
  if (f.state === "blocked") return "Blocked";
  const s = f.online ? "Online" : "Offline";
  if (f.approval) return `${s} · ${f.approval} needs your OK`;
  if (f.waiting && !f.online) return `${s} · ${f.waiting} waiting`;
  return s;
}

function Search({ friends, onOpen }: { friends: Friend[]; onOpen: (id: string) => void }) {
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<Message[]>([]);
  useEffect(() => {
    if (!q.trim()) return setHits([]);
    const t = setTimeout(() => void call<Message[]>("search", { q }).then(setHits, () => setHits([])), 150);
    return () => clearTimeout(t);
  }, [q]);
  const name = (id: string) => friends.find((f) => f.id === id)?.name ?? "";
  return (
    <>
      <label className="search"><SearchIcon /><input type="search" aria-label="Search messages" placeholder="Search messages" value={q} onChange={(e) => setQ(e.target.value)} /></label>
      {q.trim() && (
        <div className="hits">
          {hits.map((m) => (
            <button key={m.peer + m.id} className="person here" style={colorOf(m.peer)} onClick={() => { onOpen(m.peer); setQ(""); }}>
              <span><b>{name(m.peer)}</b><small>{m.out ? (m.ai ? `${m.ai.name}: ` : "You: ") : ""}{m.text}</small></span>
            </button>
          ))}
          {!hits.length && <p className="hint">No messages found.</p>}
        </div>
      )}
    </>
  );
}

/** Shows once a new version is downloaded. Never during a call, because updating closes the app. */
function Update() {
  const [version, setVersion] = useState<string | null>(null);
  const [state, setState] = useState<"" | "busy" | { error: string }>("");
  const inCall = useCall();
  useEffect(() => {
    const look = () => void updateReady().then(setVersion, () => {});
    look();
    return onEvent((e) => { if (e.type === "update") look(); });
  }, []);
  if (!version || inCall) return null;
  const go = () => { setState("busy"); installUpdate().catch((e) => setState({ error: errorText(e) })); };
  return (
    <>
      {typeof state === "object" && <Fail text={state.error} />}
      <button className="main update" title={`Version ${version} is ready`} disabled={state === "busy"} onClick={go}><RotateCw />{state === "busy" ? "Updating" : "Restart to update"}</button>
    </>
  );
}

function Main({ me, reload }: { me: Profile; reload: () => void }) {
  const [friends, setFriends] = useState<Friend[] | null>(null);
  const [current, setCurrent] = useState("");
  const [dialog, setDialog] = useState<"" | "add" | "settings" | "info">("");
  const load = useCallback(() => call<Friend[]>("friends").then((all) => { assignColors(all.map((f) => f.id)); setFriends(all); }, () => {}), []);
  useEffect(() => {
    void load();
    let t = 0;
    const un = onEvent((e) => {
      if (e.type === "signal") return void onSignal(e);
      clearTimeout(t);
      t = window.setTimeout(load, 50);
    });
    // Direct or relay can change quietly while two people stay connected.
    const slow = setInterval(load, 10_000);
    return () => { un(); clearInterval(slow); clearTimeout(t); };
  }, [load]);
  if (!friends) return null;
  const requests = friends.filter((f) => f.state === "pending_in");
  const list = friends.filter((f) => f.state !== "pending_in");
  const f = list.find((x) => x.id === current) ?? list[0];
  return (
    <main className="app">
      <aside>
        <Search friends={friends} onOpen={setCurrent} />
        <nav aria-label="Friends">
          {requests.map((r) => (
            <div className="request" key={r.id} style={colorOf(r.id)}>
              <b>{r.name} wants to be friends</b>
              <small>They say their email is {r.email}. Accept only if you sent them your link.</small>
              <div className="row">
                <button className="main" onClick={() => void call("accept_friend", { id: r.id }).then(() => setCurrent(r.id))}><Check />Accept</button>
                <button onClick={() => void call("remove_friend", { id: r.id })}><X />Decline</button>
              </div>
            </div>
          ))}
          {list.map((x) => (
            <button key={x.id} className={x.online ? "person here" : "person"} style={colorOf(x.id)} aria-current={x.id === f?.id} onClick={() => setCurrent(x.id)}>
              <Avatar who={x} online={x.online} />
              <span><b>{x.name}</b><small>{subtitle(x)}</small></span>
              {x.unread > 0 && <em aria-label={`${x.unread} unread`}>{x.unread}</em>}
            </button>
          ))}
        </nav>
        <Update />
        <button className="add" onClick={() => setDialog("add")}><UserPlus />Add a friend</button>
        <div className="you"><Avatar who={me} /><b>{me.name}</b><IconButton icon={Gear} label="Settings" onClick={() => setDialog("settings")} /></div>
      </aside>
      {f ? <Chat key={f.id} f={f} me={me.name} onInfo={() => setDialog("info")} /> : (
        <section className="chat empty">
          <div className="pair apart" aria-hidden><Avatar who={me} size={144} /><i /></div>
          <h2>Welcome, {me.name}</h2>
          <p>Send a friend your invite link to start.</p>
          <button className="main" onClick={() => setDialog("add")}><UserPlus />Add a friend</button>
        </section>
      )}
      {dialog === "add" && <AddFriend onClose={() => setDialog("")} onAdded={(id) => { setCurrent(id); setDialog(""); }} />}
      {dialog === "settings" && <Settings me={me} friends={friends} onClose={() => setDialog("")} onSaved={reload} />}
      {dialog === "info" && f && <FriendInfo f={f} onClose={() => setDialog("")} onGone={() => setDialog("")} />}
      <CallScreen friends={friends} me={me} />
    </main>
  );
}

function App() {
  const [state, setState] = useState<{ ready: boolean; me: Profile | null } | null>(null);
  const [error, setError] = useState("");
  const load = useCallback(() => call<{ ready: boolean; me: Profile | null }>("state").then(setState, (e) => setError(errorText(e))), []);
  useEffect(() => void load(), [load]);
  if (error) return <main className="setup"><div className="card stack"><Fail text={error} /></div></main>;
  if (!state) return null;
  return state.ready && state.me ? <Main me={state.me} reload={load} /> : <Setup onDone={load} />;
}

createRoot(document.getElementById("root")!).render(<><Bar /><App /></>);
