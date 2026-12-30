import { useSyncExternalStore } from "react";
import { call, errorText, onPopup, tellCall, tellPopup, type AppEvent, type State } from "./api";

type Phase = "calling" | "ringing" | "connecting" | "live" | "ended";
export interface CallView {
  phase: Phase; peer: string; id: string; video: boolean; notice: string;
  muted: boolean; cameraOff: boolean; hasCamera: boolean; since: number;
  /** Small, in the side bar, so the chats are in reach. */
  small: boolean;
  local: MediaStream | null; remote: MediaStream | null;
}

const ICE: RTCConfiguration = {
  bundlePolicy: "max-bundle",
  iceServers: [{ urls: ["stun:stun.cloudflare.com:3478", "stun:stun.l.google.com:19302"] }],
};
const RING_FOR = 45_000;
const CONNECT_FOR = 25_000;

let view: CallView | null = null;
let pc: RTCPeerConnection | null = null;
let offer: { sdp: string } | null = null;
let timer = 0;
const subs = new Set<() => void>();

function set(v: Partial<CallView> | null) {
  view = v === null ? null : { ...view!, ...v };
  subs.forEach((f) => f());
  if (copyFor && view) look();
}
export const useCall = () => useSyncExternalStore((f) => (subs.add(f), () => void subs.delete(f)), () => view);

const signal = (kind: string, data: object = {}, to = view!) => call("signal", { id: to.peer, call: to.id, kind, data });
const kindName = (v: CallView) => (v.video ? "video call" : "voice call");
const note = (v: CallView, text: string) => void call("note", { id: v.peer, text }).catch(() => {});

/** Rings, and stops ringing. The app does it and not the page, so it also works while the window is hidden. */
const tell = (state: "in" | "out" | "on" | "off") => { if (view) tellCall(state, view); };

function clean() {
  stopCopy();
  tell("off");
  clearTimeout(timer);
  if (pc) { pc.onconnectionstatechange = null; pc.ontrack = null; pc.close(); pc = null; }
  view?.local?.getTracks().forEach((t) => t.stop());
  offer = null;
  if (view) void call("close_tunnel", { call: view.id }).catch(() => {});
}

/** Adds the way through our own connection to the friend, for homes with no direct path. It ranks last, so a direct path wins. */
async function addTunnel(p: RTCPeerConnection, peer: string, id: string) {
  try {
    const { ip, port } = await call<{ ip: string; port: number }>("open_tunnel", { id: peer, call: id });
    if (view?.id !== id) return void call("close_tunnel", { call: id });
    await p.addIceCandidate({ candidate: `candidate:1 1 udp 1 ${ip} ${port} typ host`, sdpMLineIndex: 0 });
  } catch { /* The direct ways may still work. */ }
}

/** Reads the current phase afresh, since it can change during any await. */
const isNow = (id: string, phase: Phase) => view?.id === id && view.phase === phase;

/** Shows why the call is over for a moment, then closes the call screen. */
function finish(notice: string, history: string) {
  if (!view || view.phase === "ended") return;
  const v = view;
  clean();
  note(v, history);
  set({ phase: "ended", notice, local: null, remote: null });
  timer = window.setTimeout(() => set(null), notice ? 3500 : 0);
}

function lasted(v: CallView) {
  const s = Math.round((Date.now() - v.since) / 1000);
  const t = s < 60 ? `${s} sec` : `${Math.floor(s / 60)} min`;
  return `${v.video ? "Video call" : "Voice call"}, ${t}`;
}

async function media(video: boolean) {
  const audio = { echoCancellation: true, noiseSuppression: true, autoGainControl: true };
  if (!navigator.mediaDevices) throw new Error("This computer does not let NotBadChat use the microphone");
  try {
    return await navigator.mediaDevices.getUserMedia({ audio, video: video && { width: { ideal: 1280 }, height: { ideal: 720 } } });
  } catch (e) {
    const name = (e as DOMException).name;
    // No camera, or another app has it: join with sound only.
    if (video && name !== "NotAllowedError") return media(false);
    if (name === "NotAllowedError") throw new Error(`Allow ${video ? "the camera and microphone" : "the microphone"} for NotBadChat in your computer's privacy settings, then try again`);
    if (name === "NotFoundError") throw new Error("No microphone found");
    throw new Error("The microphone could not be started. Another app may be using it");
  }
}

/** Someone who hides their IP address asks no STUN server. The core takes the addresses out of what both sides
    send, so the only way left is the tunnel. See crates/core/src/hide.rs. */
const servers = async () => ((await call<State>("state")).hide_ip ? { ...ICE, iceServers: [] } : ICE);

function connection(id: string, local: MediaStream, ice: RTCConfiguration) {
  const p = new RTCPeerConnection(ice);
  const remote = new MediaStream();
  local.getTracks().forEach((t) => p.addTrack(t, local));
  p.ontrack = (e) => {
    remote.addTrack(e.track);
    set({ remote });
  };
  p.onconnectionstatechange = () => {
    if (view?.id !== id) return;
    if (p.connectionState === "connected") {
      clearTimeout(timer);
      set({ phase: "live", since: view.since || Date.now() });
    } else if (p.connectionState === "failed") {
      const was = view;
      void signal("end", { reason: "failed" }).catch(() => {});
      if (was.since) finish("The connection was lost", lasted(was));
      else noPath();
    }
  };
  return p;
}

function noPath() {
  finish("The call could not get through. Check the internet on both sides, then try again.", `The ${kindName(view!)} could not connect`);
}

function connectBy(id: string) {
  clearTimeout(timer);
  timer = window.setTimeout(() => {
    if (view?.id !== id || view.phase !== "connecting") return;
    void signal("end", { reason: "failed" }).catch(() => {});
    noPath();
  }, CONNECT_FOR);
}

/** Collects network addresses for a moment so one message carries them all. */
export function gathered(p: RTCPeerConnection) {
  return new Promise<string>((ok) => {
    const done = () => ok(p.localDescription!.sdp);
    if (p.iceGatheringState === "complete") return done();
    const t = setTimeout(done, 2500);
    p.addEventListener("icegatheringstatechange", () => {
      if (p.iceGatheringState === "complete") { clearTimeout(t); done(); }
    });
  });
}

const blank = (peer: string, id: string, video: boolean, phase: Phase): CallView => ({
  phase, peer, id, video, notice: "", muted: false, cameraOff: false, hasCamera: false, since: 0, small: false, local: null, remote: null,
});

export async function startCall(peer: string, video: boolean) {
  if (view && view.phase !== "ended") return;
  clearTimeout(timer);
  const id = crypto.randomUUID();
  set(null);
  view = blank(peer, id, video, "calling");
  tell("on");
  set({});
  try {
    const ice = await servers();
    const local = await media(video);
    if (!isNow(id, "calling")) return local.getTracks().forEach((t) => t.stop());
    set({ local, hasCamera: local.getVideoTracks().length > 0 });
    const p = (pc = connection(id, local, ice));
    if (video && !local.getVideoTracks().length) p.addTransceiver("video", { direction: "recvonly" });
    await p.setLocalDescription(await p.createOffer());
    const sdp = await gathered(p);
    if (!isNow(id, "calling")) return;
    await signal("offer", { sdp, video });
    if (!isNow(id, "calling")) return;
    tell("out");
    timer = window.setTimeout(() => {
      if (view?.id !== id) return;
      void signal("end", { reason: "missed" }).catch(() => {});
      finish("No answer", `${video ? "Video" : "Voice"} call, no answer`);
    }, RING_FOR);
  } catch (e) {
    if (view?.id === id) finish(errorText(e), `The ${kindName(view)} could not start`);
  }
}

export async function acceptCall() {
  if (view?.phase !== "ringing" || !offer) return;
  const { id, video } = view, { sdp } = offer;
  tell("on");
  set({ phase: "connecting" });
  connectBy(id);
  try {
    const ice = await servers();
    const local = await media(video);
    if (!isNow(id, "connecting")) return local.getTracks().forEach((t) => t.stop());
    set({ local, hasCamera: local.getVideoTracks().length > 0 });
    connectBy(id);
    const p = (pc = connection(id, local, ice));
    await p.setRemoteDescription({ type: "offer", sdp });
    await p.setLocalDescription(await p.createAnswer());
    void addTunnel(p, view.peer, id);
    const answer = await gathered(p);
    if (view?.id !== id) return;
    await signal("answer", { sdp: answer });
  } catch (e) {
    if (view?.id !== id) return;
    void signal("end", { reason: "failed" }).catch(() => {});
    finish(errorText(e), `The ${kindName(view)} could not connect`);
  }
}

export const setSmall = (small: boolean) => { if (view) set({ small }); };
/** Whether the friend's picture is there to show. */
export const isSeen = (v: CallView) => v.video && v.phase === "live" && !!v.remote?.getVideoTracks().length;

/* The popup is another page, and a page can't be given a stream. So it gets a call of its own, inside this computer. */
let copyFor = "";
let copy: RTCPeerConnection | null = null;
function look() {
  const v = view!, seen = isSeen(v);
  tellPopup({ type: "view", view: { peer: v.peer, since: v.since, phase: v.phase, muted: v.muted, seen } });
  if (seen && !copy) void sendCopy(v.remote!);
}
async function sendCopy(s: MediaStream) {
  const p = (copy = new RTCPeerConnection());
  try {
    // The popup is small, so a small picture will do.
    p.addTransceiver(s.getVideoTracks()[0], { direction: "sendonly", sendEncodings: [{ scaleResolutionDownBy: 2, maxFramerate: 24 }] });
    await p.setLocalDescription(await p.createOffer());
    const sdp = await gathered(p);
    if (copy === p) tellPopup({ type: "offer", sdp });
  } catch { /* The popup shows their picture or letter instead. */ }
}
function stopCopy() {
  copyFor = "";
  copy?.close();
  copy = null;
}
export const watchPopup = () => onPopup((m) => {
  if (m.type === "gone") return stopCopy();
  if (!view || view.phase === "ended") return;
  if (m.type === "hello") { stopCopy(); copyFor = view.id; look(); }
  else if (m.type === "mute") toggle("muted");
  else if (m.type === "end") endCall();
  else if (m.type === "answer") void copy?.setRemoteDescription({ type: "answer", sdp: m.sdp }).catch(() => {});
});

export function endCall() {
  if (!view) return;
  if (view.phase === "ended") { clearTimeout(timer); return set(null); }
  const v = view;
  void signal("end", { reason: v.phase === "ringing" ? "declined" : v.phase === "calling" ? "missed" : "hangup" }).catch(() => {});
  finish("", v.since ? lasted(v) : v.phase === "ringing" ? `You declined a ${kindName(v)}` : `You cancelled a ${kindName(v)}`);
}

/** For a friend who was just blocked or removed. They are told nothing more. */
export const dropCall = (peer: string) => { if (view?.peer === peer) { clean(); set(null); } };

export function toggle(what: "muted" | "cameraOff") {
  if (!view?.local) return;
  const off = !view[what];
  (what === "muted" ? view.local.getAudioTracks() : view.local.getVideoTracks()).forEach((t) => (t.enabled = !off));
  set({ [what]: off });
}

export async function onSignal(e: Extract<AppEvent, { type: "signal" }>) {
  if (e.kind === "offer") {
    if (typeof e.data?.sdp !== "string") return;
    const busy = view && view.phase !== "ended";
    if (busy) {
      const crossed = view!.phase === "calling" && view!.peer === e.peer;
      // Both called at once. The smaller id wins on both sides, so exactly one call goes on.
      if (crossed && view!.id < e.call) return;
      if (!crossed) return void call("signal", { id: e.peer, call: e.call, kind: "end", data: { reason: "busy" } }).catch(() => {});
      clean();
    }
    clearTimeout(timer);
    view = blank(e.peer, e.call, !!e.data.video, "ringing");
    offer = { sdp: e.data.sdp };
    // An open dialog would cover the call.
    document.querySelectorAll<HTMLDialogElement>("dialog[open]").forEach((d) => d.close());
    set({});
    tell("in");
    timer = window.setTimeout(() => {
      if (view?.id === e.call && view.phase === "ringing") finish("", `Missed ${kindName(view)}`);
    }, RING_FOR + 5000);
    return;
  }
  if (!view || view.id !== e.call || view.peer !== e.peer) return;
  if (e.kind === "answer" && view.phase === "calling" && pc) {
    tell("on");
    set({ phase: "connecting" });
    connectBy(e.call);
    try { await pc.setRemoteDescription({ type: "answer", sdp: String(e.data?.sdp) }); await addTunnel(pc, e.peer, e.call); } catch { noPath(); }
  } else if (e.kind === "end") {
    const v = view;
    if (v.since) return finish("Call ended", lasted(v));
    if (v.phase === "ringing") return finish("", `Missed ${kindName(v)}`);
    const why: Record<string, [string, string]> = {
      declined: ["Call declined", `${v.video ? "Video" : "Voice"} call, declined`],
      busy: ["They are on another call", `${v.video ? "Video" : "Voice"} call, busy`],
    };
    const [a, b] = (Object.hasOwn(why, String(e.data?.reason)) ? why[e.data.reason] : null) ?? ["The call could not connect", `The ${kindName(v)} could not connect`];
    finish(a, b);
  }
}
