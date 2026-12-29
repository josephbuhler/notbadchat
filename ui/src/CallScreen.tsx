import { Mic, MicOff, Phone, PhoneOff, Video, VideoOff, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Friend } from "./api";
import { acceptCall, endCall, toggle, useCall } from "./call";
import { Avatar } from "./parts";

function Stream({ s, mine }: { s: MediaStream | null; mine?: boolean }) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const v = ref.current!;
    if (v.srcObject !== s) v.srcObject = s;
    void v.play().catch(() => {});
  });
  return <video ref={ref} className={mine ? "mine" : "theirs"} autoPlay playsInline muted={mine} />;
}

function Clock({ since }: { since: number }) {
  const [, tick] = useState(0);
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1000); return () => clearInterval(t); }, []);
  const s = Math.max(0, Math.floor((Date.now() - since) / 1000));
  return <>{Math.floor(s / 60)}:{String(s % 60).padStart(2, "0")}</>;
}

export function CallScreen({ friends }: { friends: Friend[] }) {
  const c = useCall();
  if (!c) return null;
  const f = friends.find((x) => x.id === c.peer) ?? { name: "Friend", avatar: "" };
  const kind = c.video ? "video" : "voice";
  const words = { calling: `Calling ${f.name}`, ringing: `Incoming ${kind} call`, connecting: "Connecting", live: "", ended: c.notice }[c.phase];
  const showVideo = c.video && c.phase === "live" && !!c.remote?.getVideoTracks().length;
  return (
    <div className="call" role="dialog" aria-label={`${kind} call with ${f.name}`}>
      <Stream s={c.remote} />
      <div className={showVideo ? "caller small" : "caller"}>
        {!showVideo && <Avatar who={f} size={96} />}
        <h2>{f.name}</h2>
        <p aria-live="polite">{c.phase === "live" ? <Clock since={c.since} /> : words}</p>
      </div>
      {c.hasCamera && c.phase !== "ended" && !c.cameraOff && <Stream s={c.local} mine />}
      <div className="controls">
        {c.phase === "ringing" ? (
          <>
            <button className="main" autoFocus onClick={() => void acceptCall()}>{c.video ? <Video /> : <Phone />}Answer</button>
            <button className="danger" onClick={endCall}><PhoneOff />Decline</button>
          </>
        ) : c.phase === "ended" ? (
          <button onClick={endCall}><X />Close</button>
        ) : (
          <>
            <button disabled={!c.local} aria-pressed={c.muted} onClick={() => toggle("muted")}>{c.muted ? <MicOff /> : <Mic />}{c.muted ? "Unmute" : "Mute"}</button>
            {c.hasCamera && <button aria-pressed={c.cameraOff} onClick={() => toggle("cameraOff")}>{c.cameraOff ? <VideoOff /> : <Video />}{c.cameraOff ? "Turn camera on" : "Turn camera off"}</button>}
            <button className="danger" onClick={endCall}><PhoneOff />{c.phase === "calling" ? "Cancel" : "End"}</button>
          </>
        )}
      </div>
    </div>
  );
}
