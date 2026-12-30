import { Check, CheckCheck, ChevronUp, Clock, CornerUpLeft, ImagePlus, Phone, SendHorizontal, Trash2, User, Video, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { call, errorText, onEvent, prepareImage, type Draft, type Friend, type ImageInfo, type Message } from "./api";
import { Bar } from "./Bar";
import { startCall, useCall } from "./call";
import { aiColor, colorOf } from "./color";
import { Avatar, AiIcon, Fail, IconButton } from "./parts";

const cache = new Map<string, string>();

// The space is held before the image loads, so the chat never jumps.
const pictureWidth = ({ w, h }: ImageInfo) => Math.max(160, Math.min(360, w || 360, (320 * (w || 1)) / (h || 1)));

function Picture({ m, onOpen }: { m: Message; onOpen: (url: string, name: string) => void }) {
  const key = `${m.peer}/${m.id}`;
  const [url, setUrl] = useState(cache.get(key) ?? "");
  const [gone, setGone] = useState(false);
  useEffect(() => {
    if (url) return;
    let live = true;
    call<string>("image", { id: m.peer, msg: m.id }).then(
      (u) => {
        if (cache.size > 60) cache.delete(cache.keys().next().value!);
        cache.set(key, u);
        if (live) setUrl(u);
      },
      () => live && setGone(true),
    );
    return () => { live = false; };
  }, [key]);
  const { w, h, name } = m.image!;
  return (
    <button className="picture" style={{ aspectRatio: `${w || 1} / ${h || 1}` }} onClick={() => url && onOpen(url, name)} aria-label={`Open ${name}`}>
      {url ? <img src={url} alt={name} /> : gone ? "Image not available" : ""}
    </button>
  );
}

const time = (ts: number) => new Date(ts).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
const day = (ts: number) => new Date(ts).toLocaleDateString([], { weekday: "long", month: "short", day: "numeric" });
const dayName = (ts: number) => {
  const d = new Date();
  if (day(ts) === day(+d)) return "Today";
  d.setDate(d.getDate() - 1);
  return day(ts) === day(+d) ? "Yesterday" : day(ts);
};
/** Messages close together from the same sender read as one group, with one time under the last. */
const together = (a?: Message, b?: Message) =>
  !!a && !!b && a.author !== "note" && a.author === b.author && a.out === b.out && a.state === b.state && a.ai?.id === b.ai?.id && a.to_ai?.id === b.to_ai?.id
  && b.ts - a.ts < 180_000 && day(a.ts) === day(b.ts);

function Item({ m, f, me, prev, next, onOpen }: { m: Message; f: Friend; me: string; prev?: Message; next?: Message; onOpen: (u: string, n: string) => void }) {
  const [error, setError] = useState("");
  const first = !together(prev, m), last = !together(m, next);
  const newDay = !prev || day(prev.ts) !== day(m.ts);
  const act = (cmd: string) => call(cmd, { id: m.peer, msg: m.id }).catch((e) => setError(errorText(e)));
  const Mark = m.state === "waiting" ? Clock : CheckCheck;
  const status = m.state === "waiting" ? (f.online ? "Sending" : `Waiting for ${f.name}`) : m.state === "delivered" ? "Delivered" : "";
  return (
    <>
      {newDay && <div className="day">{dayName(m.ts)}</div>}
      {m.author === "note" ? (
        <div className="day">{m.text} · {time(m.ts)}</div>
      ) : (
        <div className={`msg ${m.out ? "out" : "in"} by-${m.author} ${first ? "first" : ""} ${last ? "last" : ""}`} style={m.ai ? aiColor(m.ai) : undefined}>
          {first && m.ai && <strong><AiIcon />{m.ai.name} · for {m.out ? me : f.name}</strong>}
          {first && m.to_ai && <strong><CornerUpLeft />To {m.to_ai.name}</strong>}
          <div className="bubble" style={m.image ? { width: pictureWidth(m.image) } : undefined}>
            {m.image && <Picture m={m} onOpen={onOpen} />}
            {m.text && <span>{m.text}</span>}
          </div>
          {m.state === "approval" ? (
            <div className="row">
              <button className="main" onClick={() => void act("approve")}><Check />Send it</button>
              <button onClick={() => void act("discard")}><Trash2 />Discard</button>
            </div>
          ) : last && (
            <small className="stamp">{time(m.ts)}{status && <> · {status}<Mark /></>}</small>
          )}
          <Fail text={error} />
        </div>
      )}
    </>
  );
}

function Composer({ f, answer }: { f: Friend; answer?: Message }) {
  const [text, setText] = useState("");
  const [image, setImage] = useState<Draft | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [skip, setSkip] = useState("");
  const [drag, setDrag] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  // The last message came from their AI, so what you type answers it unless you say otherwise.
  const to = answer && skip !== answer.id ? answer : undefined;

  const pick = async (file?: File | null) => {
    if (!file) return;
    setError("");
    try {
      const d = await prepareImage(file);
      setImage((old) => { if (old) URL.revokeObjectURL(old.url); return d; });
      area.current?.focus();
    } catch (e) { setError(errorText(e)); }
  };
  useLayoutEffect(() => {
    const t = area.current!;
    t.style.height = "40px";
    t.style.height = `${Math.min(160, Math.max(40, t.scrollHeight + 2))}px`;
  }, [text]);
  useEffect(() => {
    const over = (e: DragEvent) => { e.preventDefault(); setDrag(true); };
    const out = (e: DragEvent) => { if (!e.relatedTarget) setDrag(false); };
    const drop = (e: DragEvent) => { e.preventDefault(); setDrag(false); void pick(e.dataTransfer?.files[0]); };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", out);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", out);
      window.removeEventListener("drop", drop);
    };
  }, []);

  const send = async () => {
    if (busy || (!text.trim() && !image)) return;
    setBusy(true);
    setError("");
    try {
      const im = image && { name: image.name, mime: image.mime, w: image.w, h: image.h, data: image.data };
      await call("send", { id: f.id, text: text.trim(), image: im, reply_to: to?.id });
      if (image) URL.revokeObjectURL(image.url);
      setText("");
      setImage(null);
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
    area.current?.focus();
  };

  return (
    <footer className={drag ? "composer drag" : "composer"}>
      <Fail text={error} />
      {to?.ai && <div className="chip" style={aiColor(to.ai)}><span><AiIcon />Replying to {f.name}'s {to.ai.name}</span><button onClick={() => setSkip(to.id)}><User />Reply to {f.name} instead</button></div>}
      {image && (
        <div className="preview">
          <img src={image.url} alt="" />
          <span className="grow">{image.name}</span>
          <IconButton icon={X} label="Remove image" onClick={() => { URL.revokeObjectURL(image.url); setImage(null); }} />
        </div>
      )}
      <div className="row end">
        <label className="button icon" title="Add an image"><ImagePlus /><input type="file" aria-label="Add an image" accept="image/*" hidden onChange={(e) => { void pick(e.target.files?.[0]); e.target.value = ""; }} /></label>
        <textarea ref={area} rows={1} className="grow" aria-label={`Message ${f.name}`} placeholder={drag ? "Drop the image here" : `Message ${f.name}`} value={text} maxLength={20000} autoFocus
          onChange={(e) => setText(e.target.value)}
          onPaste={(e) => { const file = [...e.clipboardData.files].find((x) => x.type.startsWith("image/")); if (file) { e.preventDefault(); void pick(file); } }}
          onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); } }} />
        <button className="main" disabled={busy || (!text.trim() && !image)} onClick={() => void send()}><SendHorizontal />Send</button>
      </div>
    </footer>
  );
}

export function Chat({ f, me, onInfo }: { f: Friend; me: string; onInfo: () => void }) {
  const [list, setList] = useState<Message[] | null>(null);
  const [count, setCount] = useState(60);
  const [open, setOpen] = useState<{ url: string; name: string } | null>(null);
  const [error, setError] = useState("");
  const inCall = useCall();
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const oldHeight = useRef(0);

  const load = useCallback(async () => {
    try {
      setList(await call<Message[]>("messages", { id: f.id, limit: count }));
      if (document.hasFocus()) await call("mark_read", { id: f.id });
    } catch (e) { setError(errorText(e)); }
  }, [f.id, count]);
  useEffect(() => {
    void load();
    const un = onEvent((e) => { if (e.type === "messages" && e.peer === f.id) void load(); });
    const focus = () => void call("mark_read", { id: f.id });
    window.addEventListener("focus", focus);
    return () => { un(); window.removeEventListener("focus", focus); };
  }, [load]);
  useLayoutEffect(() => {
    const b = box.current;
    if (!b) return;
    if (oldHeight.current) { b.scrollTop += b.scrollHeight - oldHeight.current; oldHeight.current = 0; }
    else if (stick.current) b.scrollTop = b.scrollHeight;
  }, [list]);

  // Resizing the window, or a taller message box, keeps the newest message in view.
  useEffect(() => {
    const b = box.current;
    if (!b) return;
    const o = new ResizeObserver(() => { if (stick.current) b.scrollTop = b.scrollHeight; });
    o.observe(b);
    return () => o.disconnect();
  }, [f.state]);

  const last = list?.filter((m) => m.author !== "note").at(-1);
  const canCall = f.online && f.state === "friend" && !inCall;
  return (
    <section className="chat" style={colorOf(f.id)}>
      <header className={f.online ? "top here" : "top"}>
        <button className="who" onClick={onInfo} aria-label={`About ${f.name}`}>
          <Avatar who={f} size={48} online={f.online} />
          <span>
            <b>{f.name}</b>
            <small className="status"><i className={f.online ? "dot on" : "dot"} />{f.online ? (f.direct === false ? "Online · through a relay" : f.direct ? "Online · direct connection" : "Online") : "Offline"}</small>
          </span>
        </button>
        <button disabled={!canCall} onClick={() => void startCall(f.id, false)}><Phone />Voice</button>
        <button disabled={!canCall} onClick={() => void startCall(f.id, true)}><Video />Video</button>
      </header>
      {f.state === "friend" ? (
        <>
          <div className="messages" ref={box} onScroll={(e) => { const b = e.currentTarget; stick.current = b.scrollHeight - b.scrollTop - b.clientHeight < 80; }}>
            {list && list.length >= count && <button className="earlier" onClick={() => { oldHeight.current = box.current!.scrollHeight; setCount(count + 100); }}><ChevronUp />Show earlier messages</button>}
            {list?.length === 0 && <p className="hint big">Say hello to {f.name}.</p>}
            {list?.map((m, i) => <Item key={m.id} m={m} f={f} me={me} prev={list[i - 1]} next={list[i + 1]} onOpen={(url, name) => setOpen({ url, name })} />)}
            <Fail text={error} />
          </div>
          <Composer key={f.id} f={f} answer={last && !last.out && last.ai ? last : undefined} />
        </>
      ) : (
        <p className="hint">{f.state === "blocked" ? `You blocked ${f.name}. Paste their link under Add a friend to undo it.` : `Waiting for ${f.name} to accept. You both need NotBadChat open.`}</p>
      )}
      {open && (
        <dialog className="lightbox" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setOpen(null)} onClick={(e) => e.currentTarget.close()} aria-label={open.name}>
          <Bar />
          <img src={open.url} alt={open.name} />
          <button autoFocus><X />Close</button>
        </dialog>
      )}
    </section>
  );
}
