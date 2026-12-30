import { RefreshCw, RotateCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { checkUpdate, errorText, installUpdate, onEvent, updateInfo, type UpdateInfo } from "./api";
import { useCall } from "./call";
import { Fail, Row } from "./parts";

function useUpdate() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const look = useCallback(() => void updateInfo().then(setInfo, () => {}), []);
  useEffect(() => { look(); return onEvent((e) => { if (e.type === "update") look(); }); }, [look]);
  return info;
}

/** Shows once a new version is downloaded. Never during a call, because updating closes the app. */
export function UpdateButton() {
  const info = useUpdate(), inCall = useCall();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  if (!info?.ready || inCall) return null;
  const go = () => { setBusy(true); setError(""); installUpdate().catch((e) => { setBusy(false); setError(errorText(e)); }); };
  return (
    <>
      <Fail text={error} />
      <button type="button" className="main update" title={`Version ${info.ready} is ready`} disabled={busy} onClick={go}><RotateCw />{busy ? "Updating" : "Restart to update"}</button>
    </>
  );
}

export function Updates() {
  const info = useUpdate();
  const [busy, setBusy] = useState(false);
  const [newest, setNewest] = useState(false);
  const [error, setError] = useState("");
  const check = async () => {
    setBusy(true); setNewest(false); setError("");
    try { setNewest(!(await checkUpdate())); } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };
  if (!info) return null;
  return (
    <>
      <div className="rows">
        <Row title={info.ready ? `Version ${info.ready} is ready` : newest ? `Version ${info.version} is the newest` : `Version ${info.version}`} note={info.ready ? `You have ${info.version}.` : "New versions download by themselves."}>
          {info.ready ? <UpdateButton /> : <button type="button" disabled={busy} onClick={() => void check()}><RefreshCw />{busy ? "Checking" : "Check for updates"}</button>}
        </Row>
      </div>
      <Fail text={error} />
    </>
  );
}
