import { Maximize2, MessageCircle, Mic, MicOff, PhoneOff, Video, VideoOff, X } from "lucide-react";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { Friend, Profile } from "./api";
import { endCall, isSeen, setSmall, toggle, useCall } from "./call";
import { colorOf } from "./color";
import { Avatar, IconButton } from "./parts";
import { behindCall } from "./theme";

/** Pictures only. CallSound plays the sound, so it goes on whatever is on screen. */
export function Stream({ s, mine, onRatio }: { s: MediaStream | null; mine?: boolean; onRatio?: (r: number) => void }) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const v = ref.current!;
    if (v.srcObject !== s) v.srcObject = s;
    void v.play().catch(() => {});
  });
  const size = () => { const v = ref.current; if (v?.videoWidth) onRatio?.(v.videoWidth / v.videoHeight); };
  return <video ref={ref} className={mine ? "mine" : "theirs"} autoPlay playsInline muted onLoadedMetadata={size} onResize={size} />;
}

export function CallSound() {
  const c = useCall(), ref = useRef<HTMLAudioElement>(null), s = c?.remote ?? null;
  const tracks = s?.getAudioTracks().length ?? 0;
  useEffect(() => {
    const a = ref.current!;
    if (a.srcObject !== s) a.srcObject = s;
    if (s) void a.play().catch(() => {});
  }, [s, tracks]);
  return <audio ref={ref} autoPlay />;
}

/** The call kept small: in the side bar while you use your chats, and in the corner of the screen while the app is away. */
export function SmallCall({ f, since, phase, muted, picture, onOpen, onMute, onEnd }: {
  f: Pick<Friend, "id" | "name" | "avatar">; since: number; phase: string; muted: boolean; picture: React.ReactNode; onOpen: () => void; onMute: () => void; onEnd: () => void;
}) {
  const words = phase === "calling" ? "Calling" : phase === "connecting" ? "Connecting" : "Call ended";
  return (
    <div className="small-call" style={colorOf(f.id)} role="group" aria-label={`Call with ${f.name}`} data-tauri-drag-region="deep">
      {picture}
      <div className="row">
        {!picture && <Avatar who={f} />}
        <span className="grow"><b>{f.name}</b><small>{phase === "live" ? <Clock since={since} /> : words}</small></span>
        <IconButton icon={Maximize2} label="Open the call" onClick={onOpen} />
      </div>
      <div className="row">
        <button disabled={phase !== "live"} aria-pressed={muted} onClick={onMute}>{muted ? <MicOff /> : <Mic />}{muted ? "Unmute" : "Mute"}</button>
        <button className="danger" onClick={onEnd}><PhoneOff />{phase === "calling" ? "Cancel" : "End"}</button>
      </div>
    </div>
  );
}

export function SideCall({ friends }: { friends: Friend[] }) {
  const c = useCall();
  if (!c?.small || c.phase === "ringing") return null;
  const f = friends.find((x) => x.id === c.peer) ?? { id: c.peer, name: "Friend", avatar: "" };
  return <SmallCall f={f} {...c} picture={isSeen(c) && <Stream s={c.remote} />} onOpen={() => setSmall(false)} onMute={() => toggle("muted")} onEnd={endCall} />;
}

function Clock({ since }: { since: number }) {
  const [, tick] = useState(0);
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1000); return () => clearInterval(t); }, []);
  const s = Math.max(0, Math.floor((Date.now() - since) / 1000));
  return <>{Math.floor(s / 60)}:{String(s % 60).padStart(2, "0")}</>;
}

/** A bubble that grows with the real sound in the stream, so you can see who is talking. */
function Voice({ s, children }: { s: MediaStream | null; children: React.ReactNode }) {
  const ref = useRef<HTMLSpanElement>(null);
  const tracks = s?.getAudioTracks().length ?? 0;
  useEffect(() => {
    if (!s || !tracks || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let a: AudioContext;
    try { a = new AudioContext(); } catch { return; }
    const an = a.createAnalyser();
    an.fftSize = 512;
    a.createMediaStreamSource(s).connect(an);
    const data = new Uint8Array(an.fftSize);
    let frame = 0, level = 0;
    const draw = () => {
      an.getByteTimeDomainData(data);
      const loud = Math.sqrt(data.reduce((n, v) => n + ((v - 128) / 128) ** 2, 0) / data.length);
      level += (Math.min(1, loud * 5) - level) * 0.3;
      if (ref.current) ref.current.style.scale = String(1 + level * 0.12);
      frame = requestAnimationFrame(draw);
    };
    draw();
    return () => { cancelAnimationFrame(frame); void a.close(); if (ref.current) ref.current.style.scale = ""; };
  }, [s, tracks]);
  return <span className="voice" ref={ref}>{children}</span>;
}

export function CallScreen({ friends, me }: { friends: Friend[]; me: Profile }) {
  const c = useCall();
  const [ratio, setRatio] = useState(16 / 9);
  const color = c && !c.small && c.phase !== "ringing" ? colorOf(c.peer)["--them"] : undefined;
  useEffect(() => behindCall(color), [color]);
  if (!c || c.small || c.phase === "ringing") return null;
  const f = friends.find((x) => x.id === c.peer) ?? { id: c.peer, name: "Friend", avatar: "" };
  const kind = c.video ? "video" : "voice";
  const words = { calling: "Calling", connecting: "Connecting", live: "", ended: c.notice }[c.phase];
  const live = c.phase === "live";
  const showVideo = isSeen(c);
  const seesMe = c.hasCamera && c.phase !== "ended" && !c.cameraOff;
  // The bubbles are apart until the two computers really connect.
  const pair = live ? "pair" : c.phase === "ended" ? "pair apart" : "pair apart reaching";
  return (
    <div className={showVideo ? "call seen" : "call"} style={{ ...colorOf(f.id), "--letters": Math.max(4, [...f.name].length) } as CSSProperties} role="dialog" aria-label={`${kind} call with ${f.name}`}>
      <div className="caller">
        <h2>{f.name}</h2>
        <p aria-live="polite">{live ? <Clock since={c.since} /> : words}</p>
      </div>
      <div className="stage" style={{ "--ratio": ratio } as CSSProperties}>
        <Stream s={c.remote} onRatio={setRatio} />
        {!showVideo && (
          <div className={pair}>
            <Voice s={live && !c.muted ? c.local : null}>{seesMe ? <Stream s={c.local} mine /> : <Avatar who={me} size={0} />}</Voice>
            <Voice s={live ? c.remote : null}><Avatar who={f} size={0} /></Voice>
          </div>
        )}
        {showVideo && seesMe && <Stream s={c.local} mine />}
      </div>
      <div className="controls">
        {c.phase === "ended" ? (
          <button onClick={endCall}><X />Close</button>
        ) : (
          <>
            <button disabled={!c.local} aria-pressed={c.muted} onClick={() => toggle("muted")}>{c.muted ? <MicOff /> : <Mic />}{c.muted ? "Unmute" : "Mute"}</button>
            {c.hasCamera && <button aria-pressed={c.cameraOff} onClick={() => toggle("cameraOff")}>{c.cameraOff ? <VideoOff /> : <Video />}{c.cameraOff ? "Turn camera on" : "Turn camera off"}</button>}
            <button onClick={() => setSmall(true)}><MessageCircle />Chats</button>
            <button className="danger" onClick={endCall}><PhoneOff />{c.phase === "calling" ? "Cancel" : "End"}</button>
          </>
        )}
      </div>
    </div>
  );
}
