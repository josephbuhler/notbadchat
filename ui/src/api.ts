import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type AiSend = "off" | "ask" | "send";
/** How an AI is shown, on both sides of a chat. */
export interface AiLabel { id: string; name: string; color: number }
export interface Ai extends AiLabel { key: string }
export interface Profile { name: string; email: string; avatar: string }
export interface ImageInfo { name: string; mime: string; w: number; h: number }
export interface Message {
  peer: string; id: string; ts: number; out: boolean;
  state: "approval" | "waiting" | "delivered" | "unread" | "read";
  author: "person" | "ai" | "note"; text: string; image: ImageInfo | null; ai: AiLabel | null; to_ai: AiLabel | null;
  /** The id of the message this replies to. */
  reply_to: string | null;
  /** Only in an open chat: that message, or null when it is not on this computer. */
  reply?: Message | null;
  reactions?: { mine: string[]; theirs: string[] };
}
/** agree: you hid your IP address before and have not agreed yet. old: their app is too old. blocked and strict: this
    network stands in the way. helper: the helper that introduces friends is out of reach. */
export type Trouble = "agree" | "old" | "blocked" | "strict" | "unknown" | "helper";
export interface Friend extends Profile {
  id: string; state: "pending_out" | "pending_in" | "friend" | "blocked";
  ais: Record<string, { send: AiSend; read: boolean }>; mute_ai: boolean; ai_muted_by_them: boolean;
  /** False when their app is too old for replies and reactions. Null until they have connected. */
  reacts: boolean | null;
  /** You compared safety numbers with them. */
  verified: boolean;
  /** There is a direct connection. Chats and calls use no other. */
  direct: boolean;
  /** Why there is none, once the app has tried for a while. */
  trouble: Trouble | null;
  online: boolean; unread: number; waiting: number; approval: string | null; last: Message | null;
}
export interface State { ready: boolean; me: Profile | null; locked: string | null }
/** Half of a safety number, from one person's key. */
export interface Half { digits: string[]; mine: boolean }
export type AppEvent =
  | { type: "friends" }
  | { type: "update" }
  | { type: "messages"; peer: string; incoming?: Message }
  | { type: "request" | "approval"; peer: string; from: string }
  | { type: "signal"; peer: string; call: string; kind: string; data: any };

/** Runs a command in the core. The browser path is only for tests. */
export async function call<T = null>(cmd: string, args: object = {}): Promise<T> {
  if (isTauri()) {
    try { return await invoke<T>("api", { cmd, args }); } catch (e) { throw new Error(String(e)); }
  }
  const r = await fetch("/api", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ cmd, args }) });
  const v = await r.json();
  if (v.error) throw new Error(v.error);
  return v.ok;
}

export function onEvent(f: (e: AppEvent) => void): () => void {
  if (isTauri()) {
    const un = listen<AppEvent>("notbadchat", (e) => f(e.payload));
    return () => void un.then((u) => u());
  }
  const s = new EventSource("/events");
  s.onmessage = (e) => f(JSON.parse(e.data));
  return () => s.close();
}

/** Tells the app what the call is doing, for its sounds and the popup. See src-tauri/src/ring.rs. */
export const tellCall = (state: "in" | "out" | "on" | "off", { id, peer, video }: { id: string; peer: string; video: boolean }) => {
  if (isTauri()) void invoke("call_state", { state, id, peer, video }).catch(() => {});
};
export const setAppSounds = (on: boolean) => { if (isTauri()) void invoke("set_sounds", { on }).catch(() => {}); };

/** The small window in the corner of the screen. Its page and the app's page tell each other these. */
export interface Glance { peer: string; since: number; phase: string; muted: boolean; seen: boolean }
export type ToPopup = { type: "view"; view: Glance } | { type: "offer"; sdp: string };
export type FromPopup = { type: "hello" | "mute" | "end" | "gone" } | { type: "answer"; sdp: string };
// A test browser has no app to carry them, so its tabs talk directly.
const tab = (name: string) => new BroadcastChannel(name);
const say = (name: string) => (message: object) => { if (isTauri()) void invoke("popup_say", { message }).catch(() => {}); else { const t = tab(name); t.postMessage(message); t.close(); } };
const hear = <T,>(name: string) => (f: (m: T) => void): (() => void) => {
  if (!isTauri()) { const t = tab(name); t.onmessage = (e) => f(e.data); return () => t.close(); }
  const un = listen<T>(name, (e) => f(e.payload));
  return () => void un.then((u) => u());
};
export const tellPopup: (m: ToPopup) => void = say("to-popup");
export const tellApp: (m: FromPopup) => void = say("from-popup");
export const onApp = hear<ToPopup>("to-popup");
export const onPopup = hear<FromPopup>("from-popup");
export const popupReady = (height: number) => { if (isTauri()) void invoke("popup_ready", { height }); };
export const popupChoice = (answer: boolean) => { if (isTauri()) void invoke("popup_choice", { answer }); };
export const popupOpenApp = () => { if (isTauri()) void invoke("popup_open_app"); };
export function onCallChoice(f: (answer: boolean) => void): () => void {
  if (!isTauri()) return () => {};
  const un = listen<boolean>("call-choice", (e) => f(e.payload));
  return () => void un.then((u) => u());
}

export const cliPath = (): Promise<string> => (isTauri() ? invoke<string>("cli_path") : Promise.resolve("notbadchat"));

/** This version, and the new one that is downloaded and waiting, if any. */
export interface UpdateInfo { version: string; ready: string | null }
/** In a test browser, ?update stands in for a new version. */
export const updateInfo = (): Promise<UpdateInfo> =>
  isTauri() ? invoke<UpdateInfo>("update_info") : Promise.resolve({ version: "0.0.0", ready: new URLSearchParams(location.search).get("update") });
/** Looks now, and says whether a new version is waiting. */
export const checkUpdate = (): Promise<boolean> => (isTauri() ? invoke<boolean>("update_check") : Promise.resolve(false));
export const installUpdate = (): Promise<void> => (isTauri() ? invoke("update_install") : Promise.resolve());

export const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const toBase64 = (b: Blob) =>
  new Promise<string>((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result).split(",")[1] ?? "");
    r.onerror = () => no(new Error("That file could not be read"));
    r.readAsDataURL(b);
  });

const KEEP = ["image/png", "image/jpeg", "image/gif", "image/webp"];
export interface Draft extends ImageInfo { data: string; url: string }

async function shrink(bmp: ImageBitmap, max: number, square = false): Promise<Blob> {
  const c = document.createElement("canvas");
  const side = Math.min(bmp.width, bmp.height);
  const [sw, sh] = square ? [side, side] : [bmp.width, bmp.height];
  const k = Math.min(1, max / Math.max(sw, sh));
  c.width = Math.max(1, Math.round(sw * k));
  c.height = Math.max(1, Math.round(sh * k));
  const g = c.getContext("2d")!;
  g.fillStyle = "#fff";
  g.fillRect(0, 0, c.width, c.height);
  g.drawImage(bmp, (bmp.width - sw) / 2, (bmp.height - sh) / 2, sw, sh, 0, 0, c.width, c.height);
  return new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error("That image could not be read"))), "image/jpeg", 0.88));
}

async function decode(f: Blob) {
  try { return await createImageBitmap(f); } catch { throw new Error("NotBadChat can't open that image. Try a PNG or JPEG"); }
}

/** Small images go as they are. Large photos are resized so they send quickly. */
export async function prepareImage(f: File): Promise<Draft> {
  const bmp = await decode(f);
  const keep = KEEP.includes(f.type) && (f.type === "image/gif" || (f.size <= 2_000_000 && Math.max(bmp.width, bmp.height) <= 2400));
  let blob: Blob = f, name = f.name || "image.png", { width: w, height: h } = bmp;
  if (!keep) {
    blob = await shrink(bmp, 2400);
    const k = Math.min(1, 2400 / Math.max(w, h));
    [w, h] = [Math.round(w * k), Math.round(h * k)];
    name = name.replace(/\.[^.]*$/, "") + ".jpg";
  }
  bmp.close();
  if (blob.size > 10 * 1024 * 1024) throw new Error("Images can be up to 10 MB");
  return { name: name.slice(0, 100), mime: blob.type, w, h, data: await toBase64(blob), url: URL.createObjectURL(blob) };
}

export async function prepareAvatar(f: File): Promise<string> {
  return "data:image/jpeg;base64," + (await toBase64(await shrink(await decode(f), 160, true)));
}
