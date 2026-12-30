// Runs inside the packaged app, only in a build with the "selftest" feature. Two machines run it: the
// host prints an invite link, and the guest gets that link. Every line it logs is checked by the workflow.
(async () => {
  if (window.selftest) return;
  window.selftest = true;
  const { invoke } = window.__TAURI_INTERNALS__;
  const { link, me, restart } = window.selftestConfig;
  const log = (what, v = "") => invoke("selftest_log", { text: `${what} ${typeof v === "string" ? v : JSON.stringify(v)}` });
  const api = (cmd, args = {}) => invoke("api", { cmd, args });
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  async function until(what, f, secs = 60) {
    for (const end = Date.now() + secs * 1000; Date.now() < end; await wait(250)) {
      const v = await f();
      if (v) return v;
    }
    throw new Error(`timed out: ${what}. On screen: ${document.body.innerText.slice(0, 400)}`);
  }
  const friend = async () => (await api("friends"))[0];
  const button = (name) => [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === name && !b.disabled);
  const press = async (name, secs) => (await until(`button ${name}`, () => button(name), secs)).click();
  const got = (id, text) => until(`message "${text}"`, async () => (await api("messages", { id })).find((m) => !m.out && m.text === text), 120);

  // What really arrived: sound and pictures, and which way they came.
  const pcs = [], copies = [];
  let trace = [];
  const mark = (t) => trace.push(`${(performance.now() / 1000).toFixed(1)}s ${t}`);
  const Real = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Real { constructor(...a) {
      super(...a);
      // The popup's copy of the picture stays inside this computer, and is made without servers.
      if (!a.length) return void copies.push(this);
      pcs.push(this);
      this.addEventListener("iceconnectionstatechange", () => mark(`ice ${this.iceConnectionState}`));
      this.addEventListener("connectionstatechange", () => mark(`connection ${this.connectionState}`));
      this.addEventListener("icecandidateerror", (e) => mark(`candidate error ${e.errorCode} ${e.url}`));
      this.timer = setInterval(async () => {
        if (this.connectionState === "closed") return clearInterval(this.timer);
        const all = [...(await this.getStats()).values()];
        const c = (id) => { const x = all.find((s) => s.id === id) ?? {}; return `${x.candidateType} ${x.address ?? x.ip ?? "?"}:${x.port}`; };
        this.pairs = all.filter((s) => s.type === "candidate-pair").map((s) => `${c(s.localCandidateId)} > ${c(s.remoteCandidateId)} ${s.state} sent ${s.requestsSent} got ${s.responsesReceived} asked ${s.requestsReceived}`);
      }, 1000);
    }
  };
  const gum = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia = (c) => gum(c).then((s) => { mark(`media ${s.getTracks().map((t) => t.label)}`); return s; }, (e) => { mark(`media refused ${e.name}: ${e.message}`); throw e; });
  async function stats() {
    const all = [...(await pcs.at(-1).getStats()).values()];
    const pair = all.find((s) => s.type === "candidate-pair" && s.nominated && s.state === "succeeded");
    const inbound = (kind) => all.find((s) => s.type === "inbound-rtp" && s.kind === kind) ?? {};
    return {
      video: inbound("video").framesDecoded ?? 0, audio: inbound("audio").packetsReceived ?? 0, sound: inbound("audio").totalAudioEnergy ?? null,
      lost: inbound("video").packetsLost ?? 0, rtt: pair?.currentRoundTripTime, remote: all.find((s) => s.id === pair?.remoteCandidateId)?.port, tunnel: pcs.at(-1).tunnelPort,
    };
  }
  const add = Real.prototype.addIceCandidate;
  Real.prototype.addIceCandidate = function (c) { this.tunnelPort = Number(c?.candidate?.split(" ")[5]); return add.call(this, c).then(() => mark(`tunnel ${c?.candidate} added`), (e) => { mark(`tunnel ${c?.candidate} refused: ${e}`); throw e; }); };
  let hiding = false;
  async function inCall(name, video) {
    await until(`${name} to connect`, () => /\d:\d\d/.test(document.querySelector(".caller")?.innerText ?? ""), 60);
    await until(`${name} to carry media`, async () => { const s = await stats(); return s.audio > 100 && (!video || s.video > 40); }, 60);
    await wait(8000);
    const s = await stats(), way = s.remote === s.tunnel ? "chat connection" : "direct";
    await log("CALL", { name, ...s, way });
    if (hiding && way === "direct") throw new Error("a hidden address was used");
  }
  /** Not in front, the app rings in its popup and not in this page, so this does what the popup's button does. */
  const answer = () => until("the call to ring", () => {
    const b = button("Answer"), rings = [...document.querySelectorAll("button")].some((x) => x.textContent.trim() === "Voice" && x.disabled);
    if (b) b.click(); else if (rings && !document.hasFocus()) return invoke("popup_choice", { answer: true }).then(() => true);
    return !!b;
  }, 60);
  /** Minimizes the app in a call, and looks if the popup gets a moving picture. The workflow takes a screenshot of it. */
  async function away() {
    const from = copies.length;
    const sent = async () => [...(await copies.at(-1).getStats()).values()].find((s) => s.type === "outbound-rtp")?.framesSent ?? 0;
    const before = (await stats()).audio;
    await invoke("plugin:window|minimize", { label: "main" });
    try {
      const frames = await until("the popup to get a picture", async () => copies.length > from && (await sent()) > 60 && sent(), 30);
      await log("AWAY", { frames, sound: (await stats()).audio - before });
    } catch (e) { await log("AWAY", { why: String(e.message).slice(0, 80), copies: copies.length - from, state: copies.at(-1)?.connectionState, signaling: copies.at(-1)?.signalingState, mine: copies.at(-1)?.localDescription?.sdp.match(/a=candidate:.*/g), theirs: copies.at(-1)?.remoteDescription?.sdp.match(/a=candidate:.*/g), sound: (await stats()).audio - before }); }
    await wait(6000);
    await invoke("popup_open_app");
    await wait(2000);
    await log("BACK", { copy: copies.at(-1)?.connectionState });
  }
  const over = () => until("the call to close", () => !document.querySelector(".call"), 30);

  const set = Real.prototype.setRemoteDescription;
  Real.prototype.setRemoteDescription = function (d) {
    mark(`${d.type} with ${d.sdp.match(/a=candidate:.*/g)?.join(" | ")}`);
    return set.call(this, window.noDirect ? { type: d.type, sdp: d.sdp.replace(/a=candidate:.*\r\n/g, "") } : d);
  };
  function type(label, text) {
    const i = document.querySelector(`[aria-label="${label}"]`);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, text);
    i.dispatchEvent(new Event("input", { bubbles: true }));
  }

  try {
    await log("ENGINE", navigator.userAgent);
    await log("SECURE", { secure: isSecureContext, media: !!navigator.mediaDevices?.getUserMedia, webrtc: !!Real });
    if (restart) {
      const f = await until("the account after a restart", async () => (await api("state")).ready && friend());
      if ((await api("messages", { id: f.id })).length < 2) throw new Error("the history did not come back after a restart");
      await log("RESTART", "ok");
      // Last, because a real permission question may wait for a person who is not there.
      await log("DEVICES", (await navigator.mediaDevices.enumerateDevices()).map((d) => d.kind));
      const r = await Promise.race([navigator.mediaDevices.getUserMedia({ audio: true }).then(() => "allowed", (e) => `${e.name}: ${e.message}`), wait(20000).then(() => "still asking")]);
      return await log("MICROPHONE", r);
    }
    const host = !link, them = host ? "Win" : "Mac";
    await invoke("selftest_mock_devices");
    await log("MEDIA", await navigator.mediaDevices.getUserMedia({ audio: true, video: true }).then((s) => { const l = s.getTracks().map((t) => t.label); s.getTracks().forEach((t) => t.stop()); return l; }, (e) => `${e.name}: ${e.message}`));
    await until("the first screen", () => document.querySelector('[aria-label="Your name"]'));
    type("Your name", me);
    type("Your email", `${me.toLowerCase()}@example.com`);
    await press("Start chatting");
    await until("the main screen", () => button("Add a friend"));
    if (host) {
      await log("LINK", (await until("the link", () => api("invite").catch(() => null))).link);
      await press("Accept", 3000);
    } else await api("add_friend", { link });
    const f = await until("the friend online", async () => { const x = await friend(); return x?.state === "friend" && x.online && x; }, 180);
    const say = (text) => api("send", { id: f.id, text });
    // Both sides wait here, so neither calls before the other is ready.
    const meet = async (point) => { await say(point); await got(f.id, point); };
    await meet("hello");
    await wait(3000);
    await log("CHAT", { them, direct: (await friend()).direct });
    const ai = (await api("ais"))[0];
    await api("set_friend", { id: f.id, ai: ai.id, send: "send" });
    await log("KEY", ai.key);

    let failed = 0;
    async function talk(name, kind, caller) {
      await meet(name);
      trace = [];
      try { await conversation(name, kind, caller); } catch (e) {
        failed++;
        await log("CALLFAIL", { name, why: String(e?.message ?? e).slice(0, 200), notes: (await api("messages", { id: f.id })).filter((m) => m.author === "note").map((m) => m.text), trace, pairs: pcs.at(-1)?.pairs });
        button("End")?.click();
        await over();
        await wait(5000);
      }
    }
    async function conversation(name, kind, caller) {
      if (caller) await press(kind); else await answer();
      await inCall(name, kind === "Video");
      if (name === "video call") await away();
      await meet(`${name} heard`);
      if (caller) await press("End");
      await over();
      await wait(1500);
    }
    await talk("video call", "Video", host);
    await talk("voice call", "Voice", !host);
    window.noDirect = true;
    await talk("video call without a direct path", "Video", !host);
    // The host hides its IP address. Nothing but the app itself keeps the call off the direct path now.
    window.noDirect = false;
    await meet("hiding next");
    await wait(3000);
    if (host) await api("hide_ip", { on: true });
    hiding = true;
    await until("the friend through a relay", async () => { const x = await friend(); return x.online && x.direct === false; }, 120);
    await log("HIDDEN", { relayed: true });
    await talk("video call with a hidden address", "Video", host);
    await meet("bye");
    await wait(3000);
    await log(failed ? "FAIL" : "DONE", `${failed} calls failed`);
  } catch (e) { await log("FAIL", String(e?.message ?? e)); }
})();
