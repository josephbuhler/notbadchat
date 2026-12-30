import { Phone, PhoneOff, Video } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useState, useSyncExternalStore } from "react";
import { call, popupChoice, popupReady, type Friend } from "./api";
import { acceptCall, endCall, useCall } from "./call";
import { colorOf } from "./color";
import { Avatar } from "./parts";

/** A call that rings: who it is, and the two answers. */
function Card({ f, video, onAnswer }: { f: Pick<Friend, "id" | "name" | "avatar">; video: boolean; onAnswer: (yes: boolean) => void }) {
  return (
    <div className="ringing" style={colorOf(f.id)} role="alertdialog" aria-label={`${f.name} is calling`}>
      <div className="row"><Avatar who={f} size={56} /><span className="grow"><b>{f.name}</b><small>Incoming {video ? "video" : "voice"} call</small></span></div>
      <div className="row">
        <button className="main" onClick={() => onAnswer(true)}>{video ? <Video /> : <Phone />}Answer</button>
        <button className="danger" onClick={() => onAnswer(false)}><PhoneOff />Decline</button>
      </div>
    </div>
  );
}

const unknown = (id: string) => ({ id, name: "Friend", avatar: "" });

const front = (f: () => void) => { for (const e of ["focus", "blur"]) addEventListener(e, f); return () => { for (const e of ["focus", "blur"]) removeEventListener(e, f); }; };

/** Inside the app while it is in front, so a call never covers what you are reading or typing. */
export function Ringing({ friends }: { friends: Friend[] }) {
  const c = useCall();
  const here = useSyncExternalStore(front, () => document.hasFocus() || !isTauri());
  // Not in front, the popup shows the call instead, and one is enough.
  if (c?.phase !== "ringing" || !here) return null;
  return <Card f={friends.find((x) => x.id === c.peer) ?? unknown(c.peer)} video={c.video} onAnswer={(yes) => (yes ? void acceptCall() : endCall())} />;
}

/** The whole page of the small window that src-tauri/src/ring.rs opens in the corner of the screen. */
export function Popup({ peer, video }: { peer: string; video: boolean }) {
  const [f, setF] = useState<Pick<Friend, "id" | "name" | "avatar"> | null>(null);
  useEffect(() => void call<Friend[]>("friends").then((all) => setF(all.find((x) => x.id === peer) ?? unknown(peer)), () => setF(unknown(peer))), [peer]);
  useEffect(() => { if (f) popupReady(); }, [f]);
  return f && <Card f={f} video={video} onAnswer={popupChoice} />;
}
