import { Check, Info, Search as SearchIcon, Settings as Gear, UserPlus, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { call, errorText, onEvent, onCallChoice, tellCall, type Friend, type Message, type Profile, type State } from "./api";
import { Bar } from "./Bar";
import { acceptCall, endCall, onSignal, watchPopup } from "./call";
import { CallScreen, CallSound, SideCall } from "./CallScreen";
import { Chat } from "./Chat";
import { assignColors, colorOf } from "./color";
import { AddFriend, FriendInfo } from "./Dialogs";
import { How } from "./How";
import { Dot, Avatar, Fail, IconButton, IpNote } from "./parts";
import { Popup, Ringing } from "./Ringing";
import { Settings } from "./Settings";
import { Setup } from "./Setup";
import { startSounds } from "./sounds";
import { UpdateButton } from "./Update";
import "./theme";
import "@fontsource-variable/mona-sans/wdth.css";
import "./styles.css";

function subtitle(f: Friend) {
  if (f.state === "pending_out") return "Waiting for them to accept";
  if (f.state === "blocked") return "Blocked";
  const s = f.online ? (f.trouble ? "Not connected" : "Online") : "Offline";
  if (f.approval) return `${s} · ${f.approval} needs your OK`;
  if (f.waiting && !f.direct) return `${s} · ${f.waiting} waiting`;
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
              <span><b>{name(m.peer)}</b><small>{m.ai?.name ?? (m.out ? "You" : name(m.peer))}: {m.text}</small></span>
            </button>
          ))}
          {!hits.length && <p className="hint">No messages found.</p>}
        </div>
      )}
    </>
  );
}

function Main({ me, reload }: { me: Profile; reload: () => void }) {
  const [friends, setFriends] = useState<Friend[] | null>(null);
  const [current, setCurrent] = useState("");
  const [dialog, setDialog] = useState<"" | "add" | "settings" | "info" | "how">("");
  const load = useCallback(() => call<Friend[]>("friends").then((all) => { assignColors(all.map((f) => f.id)); setFriends(all); }, () => {}), []);
  useEffect(() => {
    void load();
    let t = 0;
    const un = onEvent((e) => {
      if (e.type === "signal") return void onSignal(e);
      clearTimeout(t);
      t = window.setTimeout(load, 50);
    });
    const choice = onCallChoice((yes) => (yes ? void acceptCall() : endCall()));
    const popup = watchPopup();
    // From here on this page can answer a call.
    startSounds();
    tellCall("off", { id: "", peer: "", video: false });
    // Why a friend can't be reached can change quietly.
    const slow = setInterval(load, 10_000);
    return () => { un(); choice(); popup(); clearInterval(slow); clearTimeout(t); };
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
              <small>{r.email ? `They say their email is ${r.email}.` : "They gave no real email."} Accept only if you sent them your link.</small>
              <IpNote />
              <div className="row">
                <button className="main" onClick={() => void call("accept_friend", { id: r.id }).then(() => setCurrent(r.id))}><Check />Agree and accept</button>
                <button onClick={() => void call("remove_friend", { id: r.id })}><X />Decline</button>
              </div>
            </div>
          ))}
          {list.map((x) => (
            <button key={x.id} className={x.online ? "person here" : "person"} style={colorOf(x.id)} aria-current={x.id === f?.id} onClick={() => setCurrent(x.id)}>
              <Avatar who={x} online={x.online} />
              <span><b>{x.name}</b><small>{x.state !== "pending_out" && x.state !== "blocked" && <Dot on={x.online} />}{subtitle(x)}</small></span>
              {x.unread > 0 && <em aria-label={`${x.unread} unread`}>{x.unread}</em>}
            </button>
          ))}
        </nav>
        <UpdateButton />
        <SideCall friends={friends} />
        <Ringing friends={friends} />
        <button className="add" onClick={() => setDialog("add")}><UserPlus />Add a friend</button>
        <div className="you"><Avatar who={me} /><b>{me.name}</b><IconButton icon={Gear} label="Settings" onClick={() => setDialog("settings")} /></div>
      </aside>
      {f ? <Chat key={f.id} f={f} me={me.name} onInfo={() => setDialog("info")} /> : (
        <section className="chat empty">
          <div className="pair apart" aria-hidden><Avatar who={me} size={144} /><i /></div>
          <h2>Welcome, {me.name}</h2>
          <p>Send a friend your invite link to start.</p>
          <button className="main" onClick={() => setDialog("add")}><UserPlus />Add a friend</button>
          <button onClick={() => setDialog("how")}><Info />How it works</button>
        </section>
      )}
      {dialog === "add" && <AddFriend onClose={() => setDialog("")} onAdded={(id) => { setCurrent(id); setDialog(""); }} />}
      {dialog === "settings" && <Settings me={me} friends={friends} onClose={() => setDialog("")} onSaved={reload} onHow={() => setDialog("how")} />}
      {dialog === "how" && <How onClose={() => setDialog("")} />}
      {dialog === "info" && f && <FriendInfo f={f} onClose={() => setDialog("")} onGone={() => setDialog("")} />}
      <CallScreen friends={friends} me={me} />
      <CallSound />
    </main>
  );
}

function App() {
  const [state, setState] = useState<State | null>(null);
  const [error, setError] = useState("");
  const load = useCallback(() => call<State>("state").then(setState, (e) => setError(errorText(e))), []);
  useEffect(() => void load(), [load]);
  if (error) return <main className="setup"><div className="card stack"><Fail text={error} /></div></main>;
  if (!state) return null;
  return state.ready && state.me ? <Main me={state.me} reload={load} /> : <Setup onDone={load} locked={state.locked} />;
}

// A file or link dropped beside the chat must not open in place of the app.
for (const e of ["dragover", "drop"]) addEventListener(e, (x) => x.preventDefault());
// Windows pulls a list sideways with the trackpad even when there is nothing beside it. Only a long text box may move that way.
addEventListener("wheel", (e) => { if (Math.abs(e.deltaX) > Math.abs(e.deltaY) && !(e.target as Element).closest?.("input")) e.preventDefault(); }, { passive: false });

const at = new URLSearchParams(location.search), popup = at.get("popup");
if (popup) document.documentElement.classList.add("popup");
createRoot(document.getElementById("root")!).render(popup ? <Popup kind={popup} peer={at.get("peer") ?? ""} video={at.get("video") === "true"} /> : <><Bar /><App /></>);
