import { Check, CheckCheck, ChevronUp, Clock, CornerUpLeft, ImagePlus, Phone, SendHorizontal, Trash2, User, Video, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { call, errorText, onEvent, prepareImage, type Draft, type Friend, type Message } from "./api";
import { startCall, useCall } from "./call";
import { Avatar, ClaudeIcon, Fail, IconButton } from "./parts";

const cache = new Map<string, string>();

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
  // The space is held before the image loads, so the chat never jumps.
  const width = Math.max(80, Math.min(320, w || 320, (280 * (w || 1)) / (h || 1)));
  return (
    <button className="picture" style={{ width, aspectRatio: `${w || 1} / ${h || 1}` }} onClick={() => url && onOpen(url, name)} aria-label={`Open ${name}`}>
      {url ? <img src={url} alt={name} /> : gone ? "Image not available" : ""}
    </button>
  );
}

const time = (ts: number) => new Date(ts).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
const day = (ts: number) => new Date(ts).toLocaleDateString([], { weekday: "long", month: "short", day: "numeric" });

function Item({ m, f, me, prev, onOpen }: { m: Message; f: Friend; me: string; prev?: Message; onOpen: (u: string, n: string) => void }) {
  const [error, setError] = useState("");
  const newDay = !prev || day(prev.ts) !== day(m.ts);
  const act = (cmd: string) => call(cmd, { id: m.peer, msg: m.id }).catch((e) => setError(errorText(e)));
  const Mark = m.state === "waiting" ? Clock : CheckCheck;
  const status = m.state === "waiting" ? (f.online ? "Sending" : `Waiting for ${f.name}`) : m.state === "delivered" ? "Delivered" : "";
  return (
    <>
      {newDay && <div className="day">{day(m.ts)}</div>}
      {m.author === "note" ? (
        <div className="day">{m.text} · {time(m.ts)}</div>
      ) : (
        <div className={`msg ${m.out ? "out" : "in"} by-${m.author}`}>
          {m.author === "claude" && <strong><ClaudeIcon />Claude · for {m.out ? me : f.name}</strong>}
          {m.to_claude && <strong><CornerUpLeft />To Claude</strong>}
          {m.image && <Picture m={m} onOpen={onOpen} />}
          {m.text && <div className="bubble">{m.text}</div>}
          {m.state === "approval" ? (
            <div className="row">
              <button className="main" onClick={() => void act("approve")}><Check />Send it</button>
              <button onClick={() => void act("discard")}><Trash2 />Discard</button>
            </div>
          ) : (
            <small className="stamp">{time(m.ts)}{status && <> · {status}<Mark /></>}</small>
          )}
          <Fail text={error} />
        </div>
      )}
    </>
  );
}

function Composer({ f, replyToClaude }: { f: Friend; replyToClaude: string }) {
  const [text, setText] = useState("");
  const [image, setImage] = useState<Draft | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [skip, setSkip] = useState("");
  const [drag, setDrag] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const toClaude = !!replyToClaude && skip !== replyToClaude;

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
      await call("send", { id: f.id, text: text.trim(), image: im, to_claude: toClaude });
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
      {toClaude && <div className="chip"><span><ClaudeIcon />Replying to {f.name}'s Claude</span><button onClick={() => setSkip(replyToClaude)}><User />Reply to {f.name} instead</button></div>}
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

  const last = list?.filter((m) => m.author !== "note").at(-1);
  const canCall = f.online && f.state === "friend" && !inCall;
  return (
    <section className="chat">
      <header className="top">
        <button className="who" onClick={onInfo} aria-label={`About ${f.name}`}>
          <Avatar who={f} />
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
            {list?.length === 0 && <p className="hint">Say hello to {f.name}.</p>}
            {list?.map((m, i) => <Item key={m.id} m={m} f={f} me={me} prev={list[i - 1]} onOpen={(url, name) => setOpen({ url, name })} />)}
            <Fail text={error} />
          </div>
          <Composer key={f.id} f={f} replyToClaude={last && !last.out && last.author === "claude" ? last.id : ""} />
        </>
      ) : (
        <p className="hint">{f.state === "blocked" ? `You blocked ${f.name}. Paste their link under Add a friend to undo it.` : `Waiting for ${f.name} to accept. You both need GoodChat open.`}</p>
      )}
      {open && (
        <dialog className="lightbox" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setOpen(null)} onClick={(e) => e.currentTarget.close()} aria-label={open.name}>
          <img src={open.url} alt={open.name} />
          <button autoFocus><X />Close</button>
        </dialog>
      )}
    </section>
  );
}
