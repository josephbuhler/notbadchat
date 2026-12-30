import { ArrowLeft, Camera, Check, FileUp, History, RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import { call, errorText, prepareAvatar, toBase64, type Profile } from "./api";
import { anyColor } from "./color";
import { Avatar, Brand, Fail } from "./parts";

export function ProfileForm({ start, button, onSave, onEdit }: { onEdit?: (p: Profile) => void; start: Profile; button: string; onSave: (p: Profile) => Promise<unknown> }) {
  const [p, setP] = useState(start);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => onEdit?.(p), [p]);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try { await onSave(p); } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };
  return (
    <form onSubmit={submit} className="stack">
      <div className="row">
        <Avatar who={p} size={40} />
        <label className="button grow">
          <Camera />{p.avatar ? "Change photo" : "Add a photo (optional)"}
          <input type="file" accept="image/*" hidden onChange={async (e) => {
            const f = e.target.files?.[0];
            if (f) try { setP({ ...p, avatar: await prepareAvatar(f) }); } catch (e) { setError(errorText(e)); }
          }} />
        </label>
      </div>
      <input aria-label="Your name" placeholder="Your name" value={p.name} maxLength={60} autoComplete="name" onChange={(e) => setP({ ...p, name: e.target.value })} />
      <input aria-label="Your email" placeholder="Your email" type="email" value={p.email} maxLength={100} autoComplete="email" onChange={(e) => setP({ ...p, email: e.target.value })} />
      <Fail text={error} />
      <button className="main" disabled={busy || !p.name.trim() || !p.email.trim()}><Check />{button}</button>
    </form>
  );
}

/** `locked` says why the history on this computer does not open. Then only a backup helps, and starting new is not offered. */
export function Setup({ onDone, locked }: { onDone: () => void; locked: string | null }) {
  const [me, setMe] = useState<Profile>({ name: "", email: "", avatar: "" });
  const [color] = useState(anyColor);
  const [restoring, setRestoring] = useState(!!locked);
  const [file, setFile] = useState<File | null>(null);
  const [pass, setPass] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const restore = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!file) return;
    setBusy(true);
    setError("");
    try { await call("restore", { data: await toBase64(file), passphrase: pass }); onDone(); } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };
  return (
    <main className="setup">
      <div className="poster" style={{ background: color }}><div className="pair" aria-hidden><Avatar who={me} size={0} /><i /></div></div>
      <div className="card stack">
        <Brand />
        {restoring ? (
          <form className="stack" onSubmit={restore}>
            {locked && <Fail text={locked} />}
            <p>Bring back your friends and history. Use one computer at a time for the same account.</p>
            <label className="button"><FileUp />{file ? file.name : "Choose the backup file"}<input type="file" hidden onChange={(e) => setFile(e.target.files?.[0] ?? null)} /></label>
            <input type="password" aria-label="Backup password" placeholder="Backup password" value={pass} onChange={(e) => setPass(e.target.value)} />
            <Fail text={error} />
            <button className="main" disabled={busy || !file || !pass}><RotateCcw />{busy ? "Restoring" : "Restore"}</button>
            {!locked && <button type="button" onClick={() => setRestoring(false)}><ArrowLeft />Back</button>}
          </form>
        ) : (
          <>
            <p>No password, no account. Everything stays on this computer.</p>
            <ProfileForm start={me} onEdit={setMe} button="Start chatting" onSave={async (p) => { await call("setup", p); onDone(); }} />
            <button onClick={() => setRestoring(true)}><History />Restore from a backup</button>
          </>
        )}
      </div>
    </main>
  );
}
