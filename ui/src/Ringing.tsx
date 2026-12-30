import { Phone, PhoneOff, Video } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { call, onApp, popupChoice, popupOpenApp, popupReady, tellApp, type Friend, type Glance } from "./api";
import { acceptCall, endCall, gathered, useCall } from "./call";
import { SmallCall, Stream } from "./CallScreen";
import { colorOf } from "./color";
import { Avatar } from "./parts";

/** A call that rings: who it is, and the two answers. */
function Card({ f, video, size, onAnswer }: { f: Who; video: boolean; size: number; onAnswer: (yes: boolean) => void }) {
  // It can appear right under the pointer, so a click already on its way must not turn the camera on.
  const [ready, setReady] = useState(false);
  useEffect(() => { const t = setTimeout(() => setReady(true), 500); return () => clearTimeout(t); }, []);
  return (
    <div className="ringing" style={colorOf(f.id)} role="alertdialog" aria-label={`${f.name} is calling`}>
      <div className="row"><Avatar who={f} size={size} /><span className="grow"><b>{f.name}</b><small>Incoming {video ? "video" : "voice"} call</small></span></div>
      <div className="row">
        <button className="main" disabled={!ready} onClick={() => onAnswer(true)}>{video ? <Video /> : <Phone />}Answer</button>
        <button className="danger" onClick={() => onAnswer(false)}><PhoneOff />Decline</button>
      </div>
    </div>
  );
}

type Who = Pick<Friend, "id" | "name" | "avatar">;
const unknown = (id: string) => ({ id, name: "Friend", avatar: "" });

const front = (f: () => void) => { for (const e of ["focus", "blur"]) addEventListener(e, f); return () => { for (const e of ["focus", "blur"]) removeEventListener(e, f); }; };

/** Inside the app while it is in front, so a call never covers what you are reading or typing. */
export function Ringing({ friends }: { friends: Friend[] }) {
  const c = useCall();
  const here = useSyncExternalStore(front, () => document.hasFocus() || !isTauri());
  // Not in front, the popup shows the call instead, and one is enough.
  if (c?.phase !== "ringing" || !here) return null;
  return <Card f={friends.find((x) => x.id === c.peer) ?? unknown(c.peer)} video={c.video} size={40} onAnswer={(yes) => (yes ? void acceptCall() : endCall())} />;
}

/** The whole page of the small window that src-tauri/src/ring.rs opens in the corner of the screen. */
export function Popup({ kind, peer, video }: { kind: string; peer: string; video: boolean }) {
  const [f, setF] = useState<Who | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => void call<Friend[]>("friends").then((all) => setF(all.find((x) => x.id === peer) ?? unknown(peer)), () => setF(unknown(peer))), [peer]);
  useEffect(() => {
    if (!f) return;
    // The window fits itself around what is shown. A hidden window never draws, so a ResizeObserver only helps once it is seen.
    let was = 0;
    const fit = () => { const h = ref.current!.offsetHeight; if (h && h !== was) popupReady((was = h)); };
    const o = new MutationObserver(fit), seen = new ResizeObserver(fit);
    // Another font would give another height.
    const fonts = Promise.all(["800 22px", "400 14px", "600 14px"].map((x) => document.fonts.load(`${x} "Mona Sans Variable"`))).catch(() => {});
    let live = true;
    void Promise.race([fonts, new Promise((ok) => setTimeout(ok, 400))]).then(() => {
      if (!live) return;
      fit();
      o.observe(ref.current!, { childList: true, subtree: true });
      seen.observe(ref.current!);
    });
    return () => { live = false; o.disconnect(); seen.disconnect(); };
  }, [f]);
  return f && <div ref={ref}>{kind === "ring" ? <Card f={f} video={video} size={56} onAnswer={popupChoice} /> : <Away f={f} />}</div>;
}

/** The call while the app is minimized or closed to the tray. */
function Away({ f }: { f: Who }) {
  const [v, setV] = useState<Glance | null>(null);
  const [s, setS] = useState<MediaStream | null>(null);
  useEffect(() => {
    let p: RTCPeerConnection | null = null;
    const un = onApp(async (m) => {
      if (m.type === "view") return setV(m.view);
      p?.close();
      const now = (p = new RTCPeerConnection());
      let track: MediaStreamTrack;
      now.ontrack = (e) => { track = e.track; };
      // Until the picture really comes, their own picture or letter is better than a black box.
      now.onconnectionstatechange = () => { if (p === now) setS(now.connectionState === "connected" ? new MediaStream([track]) : null); };
      try {
        await now.setRemoteDescription({ type: "offer", sdp: m.sdp });
        await now.setLocalDescription(await now.createAnswer());
        tellApp({ type: "answer", sdp: await gathered(now) });
      } catch { /* Their picture or letter is shown instead. */ }
    });
    tellApp({ type: "hello" });
    // The first hello can be too early for the listeners on either side.
    const again = setTimeout(() => setV((v) => { if (!v) tellApp({ type: "hello" }); return v; }), 700);
    return () => { un(); clearTimeout(again); p?.close(); };
  }, []);
  if (!v) return null;
  return <SmallCall f={f} {...v} picture={v.seen && s && <Stream s={s} />} onOpen={popupOpenApp} onMute={() => tellApp({ type: "mute" })} onEnd={() => tellApp({ type: "end" })} />;
}
